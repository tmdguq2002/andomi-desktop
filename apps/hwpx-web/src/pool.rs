use super::*;
use tokio::sync::OwnedSemaphorePermit;

pub type Permit = (OwnedSemaphorePermit, OwnedSemaphorePermit);
/// Slots shared by everyone, of which one account can hold only some.
pub struct Pool {
    all: Arc<Semaphore>,
    each: usize,
    accounts: Mutex<HashMap<String, Arc<Semaphore>>>,
}
impl Pool {
    pub fn new(all: usize, each: usize) -> Self {
        Self {
            all: Arc::new(Semaphore::new(all)),
            each,
            accounts: Default::default(),
        }
    }
    fn account(&self, s: &Session) -> Arc<Semaphore> {
        self.accounts
            .lock()
            .unwrap()
            .entry(s.account_key().to_owned())
            .or_insert_with(|| Arc::new(Semaphore::new(self.each)))
            .clone()
    }
    // Always the account slot first, so an account queues behind itself.
    pub fn try_acquire(&self, s: &Session) -> Result<Permit> {
        let own = self.account(s).try_acquire_owned().map_err(|_| "busy")?;
        let all = self.all.clone().try_acquire_owned().map_err(|_| "busy")?;
        Ok((own, all))
    }
    pub async fn acquire(&self, s: &Session) -> Permit {
        let own = self.account(s).acquire_owned().await.expect("open pool");
        let all = self.all.clone().acquire_owned().await.expect("open pool");
        (own, all)
    }
    pub fn clean(&self) {
        // Waiters and running work hold a second reference.
        self.accounts
            .lock()
            .unwrap()
            .retain(|_, slots| Arc::strong_count(slots) > 1);
    }
}
