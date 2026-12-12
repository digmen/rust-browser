// jsvm: запуск движка. Устройство — в src/jsvm/mod.rs.
#[path = "../jsvm/mod.rs"] mod jsvm;
fn main() { jsvm::start() }
