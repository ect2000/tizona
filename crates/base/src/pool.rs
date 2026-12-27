// Modificado en Tizona (2026) a partir de GraimitoPDF 0.1.4: ver NOTICE.md.
//! Hilos persistentes. Crear hilos por página costaría una parte visible de los 2 ms de un desplazamiento.
//!
//! Un reparto puede llevar otros dentro: una página reparte sus imágenes, y cada imagen sus filas. Los trabajos vivos están en
//! una lista y quien no tiene nada que hacer se apunta al más antiguo que aún tenga tareas sin empezar; así primero salen las
//! tareas grandes, y al quedarse sin ellas los hilos libres ayudan con lo de dentro de las que siguen.
//!
//! Quien reparte solo hace tareas de su propio trabajo, y luego espera a las que otros tengan a medias. No coge tareas ajenas
//! mientras espera: podría volver a entrar en algo que tenga cogido. Y no hay interbloqueo: cada uno espera a trabajos de dentro
//! del suyo, nunca al revés.
use std::any::Any;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::{Thread, current, park};
use std::time::{Duration, Instant};

type Task = dyn Fn(usize) + Sync;

/// Lo que se espera despierto antes de dormirse. Una página encadena decenas de repartos de unos microsegundos, y despertar a
/// un hilo cuesta tanto como lo que se le va a dar.
const AWAKE: Duration = Duration::from_micros(50);

struct Job {
    // Válido mientras `run` no vuelva: `run` espera a que `active` sea 0 antes de salir.
    f: *const Task,
    next: AtomicUsize,
    n: usize,
    /// Trabajadores que están en él, sin contar a quien lo reparte. Solo sube con la lista cogida.
    active: AtomicUsize,
    owner: Thread,
    panic: Mutex<Option<Box<dyn Any + Send>>>,
}

// SAFETY: `f` apunta a un `dyn Fn + Sync`, que se puede llamar desde varios hilos a la vez.
unsafe impl Send for Job {}
unsafe impl Sync for Job {}

#[derive(Default)]
struct Jobs {
    /// Por orden de llegada.
    live: Vec<Arc<Job>>,
    asleep: usize,
}

struct Pool {
    jobs: Mutex<Jobs>,
    /// Trabajadores que no están en ningún trabajo.
    idle: AtomicUsize,
    /// Trabajos que han llegado. Cambia con la lista cogida y se mira sin cogerla.
    epoch: AtomicU64,
    wake: Condvar,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Hilos que trabajan a la vez, contando el que llama. `TIZONA_THREADS` lo fija en las pruebas.
pub fn threads() -> usize {
    static N: OnceLock<usize> = OnceLock::new();
    *N.get_or_init(|| {
        std::env::var("TIZONA_THREADS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get()))
            .clamp(1, 64)
    })
}

/// Si la mitad de los hilos no tiene nada que hacer. Cambia de una vez a otra: solo para elegir entre dos maneras de hacer lo
/// mismo, nunca para lo que sale ni para lo que se cobra.
pub fn spare() -> bool {
    threads() > 1 && 2 * pool().idle.load(Relaxed) >= threads()
}

fn pool() -> &'static Pool {
    static P: OnceLock<&'static Pool> = OnceLock::new();
    P.get_or_init(|| {
        let p: &'static Pool = Box::leak(Box::new(Pool {
            jobs: Mutex::default(),
            idle: AtomicUsize::new(threads() - 1),
            epoch: AtomicU64::new(0),
            wake: Condvar::new(),
        }));
        for i in 1..threads() {
            // Si el sistema no da más hilos se trabaja con los que haya.
            let _ = std::thread::Builder::new().name(format!("gr{i}")).stack_size(8 << 20).spawn(move || worker(p));
        }
        p
    })
}

/// Espera despierto a que se cumpla `done`, un rato. Devuelve si se ha cumplido.
fn soon(done: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    loop {
        for _ in 0..16 {
            if done() {
                return true;
            }
            std::hint::spin_loop();
        }
        if start.elapsed() > AWAKE {
            return false;
        }
    }
}

fn worker(p: &'static Pool) {
    loop {
        // Antes de mirar la lista: lo que llegue mientras se mira se ve después.
        let seen = p.epoch.load(Acquire);
        if let Some(job) = p.join() {
            p.idle.fetch_sub(1, Relaxed);
            drain(&job);
            p.idle.fetch_add(1, Relaxed);
            // El último avisa. Desde aquí `f` ya no vale.
            if job.active.fetch_sub(1, AcqRel) == 1 {
                job.owner.unpark();
            }
            continue;
        }
        if soon(|| p.epoch.load(Relaxed) != seen) {
            continue;
        }
        let mut jobs = lock(&p.jobs);
        jobs.asleep += 1;
        while p.epoch.load(Relaxed) == seen {
            jobs = p.wake.wait(jobs).unwrap_or_else(PoisonError::into_inner);
        }
        jobs.asleep -= 1;
    }
}

impl Pool {
    /// Se apunta al trabajo más antiguo que tenga tareas sin empezar.
    fn join(&self) -> Option<Arc<Job>> {
        let jobs = lock(&self.jobs);
        let job = jobs.live.iter().find(|j| j.next.load(Relaxed) < j.n)?;
        job.active.fetch_add(1, Relaxed);
        Some(job.clone())
    }
}

fn drain(job: &Job) {
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        loop {
            let i = job.next.fetch_add(1, Relaxed);
            if i >= job.n {
                break;
            }
            // SAFETY: ver `Job::f`.
            unsafe { (*job.f)(i) };
        }
    }));
    if let Err(e) = r {
        job.next.store(job.n, Relaxed); // nadie empieza tareas nuevas
        lock(&job.panic).get_or_insert(e);
    }
}

/// Ejecuta `f(0..n)` repartido entre los hilos y vuelve cuando han acabado todos. El reparto es dinámico:
/// `f` no puede depender del orden. Se puede llamar desde dentro de otra `f`. Un pánico de `f` se propaga a quien llama,
/// ya sin nadie trabajando.
pub fn run(n: usize, f: impl Fn(usize) + Sync) {
    if n <= 1 || threads() == 1 {
        (0..n).for_each(f);
        return;
    }
    let p = pool();
    let job = Arc::new(Job {
        // SAFETY: solo se borra la duración; `f` sigue vivo hasta que `active` llega a 0, más abajo.
        f: unsafe { std::mem::transmute::<*const (dyn Fn(usize) + Sync + '_), *const Task>(&f) },
        next: AtomicUsize::new(0),
        n,
        active: AtomicUsize::new(0),
        owner: current(),
        panic: Mutex::new(None),
    });
    let asleep = {
        let mut jobs = lock(&p.jobs);
        jobs.live.push(job.clone());
        p.epoch.fetch_add(1, Release);
        jobs.asleep
    };
    // Una tarea se la queda quien llama.
    if n > asleep {
        if asleep > 0 {
            p.wake.notify_all();
        }
    } else {
        (1..n).for_each(|_| p.wake.notify_one());
    }
    drain(&job);
    // Fuera de la lista no se apunta nadie más.
    lock(&p.jobs).live.retain(|j| !Arc::ptr_eq(j, &job));
    let idle = || job.active.load(Acquire) == 0;
    if !soon(idle) {
        while !idle() {
            park();
        }
    }
    let e = lock(&job.panic).take();
    if let Some(e) = e {
        std::panic::resume_unwind(e);
    }
}

/// Como `run`, guardando los resultados en orden.
pub fn map<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let out: Vec<Mutex<Option<T>>> = (0..n).map(|_| Mutex::new(None)).collect();
    run(n, |i| *lock(&out[i]) = Some(f(i)));
    out.into_iter().filter_map(|m| m.into_inner().unwrap_or_else(PoisonError::into_inner)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_task_once_and_in_order() {
        for n in [0, 1, 2, 7, 1000] {
            assert_eq!(map(n, |i| i * i), (0..n).map(|i| i * i).collect::<Vec<_>>());
        }
        for _ in 0..2000 {
            let c = AtomicUsize::new(0);
            run(16, |i| {
                c.fetch_add(i, Relaxed);
            });
            assert_eq!(c.into_inner(), 120);
        }
    }

    #[test]
    fn nested_concurrent_and_panicking() {
        assert_eq!(map(8, |i| map(8, |j| i * j).iter().sum::<usize>()).iter().sum::<usize>(), 784);
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| (0..200).for_each(|_| assert_eq!(map(50, |i| i).len(), 50)));
            }
        });
        let r = std::panic::catch_unwind(|| run(100, |i| assert!(i != 37)));
        assert!(r.is_err());
        assert_eq!(map(10, |i| i).len(), 10); // sigue sirviendo después de un pánico
    }

    /// Lo de dentro también se reparte: cada tarea espera a que otro hilo haya empezado su pareja.
    #[test]
    fn nested_jobs_share_threads() {
        if threads() < 4 {
            return;
        }
        let met = map(2, |_| {
            let here = AtomicUsize::new(0);
            let met = AtomicUsize::new(0);
            run(2, |_| {
                here.fetch_add(1, AcqRel);
                let start = Instant::now();
                while here.load(Acquire) < 2 && start.elapsed() < Duration::from_secs(10) {
                    std::hint::spin_loop();
                }
                met.fetch_add(here.load(Acquire) / 2, Relaxed);
            });
            met.into_inner()
        });
        assert_eq!(met, [2, 2]);
    }

    /// Tres niveles, con pánicos dentro, desde varios hilos a la vez: nadie se queda esperando y todo se hace una vez.
    #[test]
    fn deep_jobs_from_many_threads() {
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    for round in 0..60 {
                        let c = AtomicUsize::new(0);
                        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            run(5, |i| {
                                run(5, |j| {
                                    run(5, |k| {
                                        c.fetch_add(1, Relaxed);
                                        assert!(round % 3 != 0 || (i, j, k) != (2, 3, 4), "a propósito");
                                    })
                                })
                            })
                        }));
                        assert_eq!(r.is_err(), round % 3 == 0);
                        assert!(c.into_inner() <= 125);
                        assert_eq!(map(9, |i| i).len(), 9);
                    }
                });
            }
        });
    }
}
