use std::sync::{Arc, Mutex, OnceLock};

use crate::events::EventHub;
use crate::runtime::Runtime;

struct PlanRuntimeSlot {
    runtime: Mutex<Option<Arc<dyn Runtime>>>,
    hub: Mutex<Option<EventHub>>,
}

fn slot() -> &'static PlanRuntimeSlot {
    static SLOT: OnceLock<PlanRuntimeSlot> = OnceLock::new();
    SLOT.get_or_init(|| PlanRuntimeSlot {
        runtime: Mutex::new(None),
        hub: Mutex::new(None),
    })
}

/// Install the process runtime used when a live tool dispatches a plan.
pub fn install_plan_runtime(runtime: Arc<dyn Runtime>, hub: EventHub) {
    *slot().runtime.lock().expect("plan runtime slot") = Some(runtime);
    *slot().hub.lock().expect("plan hub slot") = Some(hub);
}

pub fn installed_plan_runtime() -> Option<Arc<dyn Runtime>> {
    slot().runtime.lock().expect("plan runtime slot").clone()
}

pub fn installed_plan_hub() -> Option<EventHub> {
    slot().hub.lock().expect("plan hub slot").clone()
}
