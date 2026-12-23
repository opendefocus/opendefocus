//! Per-effect render state: the instance object with its share of the process's WGPU renderer, and the create
//! and destroy actions that allocate and free it through the instance-data property.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use super::{
    Failure, HostResult, HostSuites, OFX_PROP_INSTANCE_DATA, OfxImageEffectHandle,
    OpenDefocusRenderer, Outcome, Settings, c_void, effect_props, fail, stored_suites,
};

/// Renderer of the process. Only the instances keep it alive, so its memory is freed with the last of them.
static PROCESS_RENDERER: Mutex<Weak<OpenDefocusRenderer>> = Mutex::new(Weak::new());

/// Per-instance state, reached through `kOfxPropInstanceData` on the effect property set.
#[derive(Default)]
pub struct Instance {
    /// Created on the first render.
    renderer: Option<NodeRenderer>,
}

/// The renderer of one node.
struct NodeRenderer {
    /// Keeps the renderer of the process alive for the nodes that come after this one.
    process: Arc<OpenDefocusRenderer>,
    /// What this node renders with. Each keeps what it worked out for its own settings.
    node: OpenDefocusRenderer,
}

impl Instance {
    /// Returns the renderer, creating it on first use and again after its device was lost.
    pub(super) fn renderer(&mut self, settings: &Settings) -> Outcome<&OpenDefocusRenderer> {
        if self
            .renderer
            .as_ref()
            .is_none_or(|renderer| renderer.process.is_lost())
        {
            let process = process_renderer(settings)?;
            let node = process.share();
            self.renderer = Some(NodeRenderer { process, node });
        }
        match self.renderer.as_ref() {
            Some(renderer) => Ok(&renderer.node),
            None => fail("OpenDefocus renderer is not initialized"),
        }
    }
}

/// Returns the renderer of the process, creating it when no instance holds a working one. Instances that ask at the
/// same time wait for one of them to create it.
fn process_renderer(settings: &Settings) -> Outcome<Arc<OpenDefocusRenderer>> {
    // The lock guards one pointer, which a panic cannot leave half written.
    let mut shared = PROCESS_RENDERER
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(renderer) = shared.upgrade().filter(|renderer| !renderer.is_lost()) {
        return Ok(renderer);
    }
    let renderer = pollster::block_on(OpenDefocusRenderer::new(&mut settings.clone()))
        .map(Arc::new)
        .map_err(|error| {
            Failure::Message(format!(
                "OpenDefocus renderer initialization failed: {error}"
            ))
        })?;
    *shared = Arc::downgrade(&renderer);
    Ok(renderer)
}

/// Held by the instance that renders.
static TURN: Mutex<()> = Mutex::new(());

/// Waits until no other instance renders, and keeps the next one waiting while the guard lives. Every render at the same
/// time needs its own graphics memory: four 1080p nodes took two to three times as much as one after the other, for at
/// most 10% less time.
pub(super) fn take_turn() -> MutexGuard<'static, ()> {
    // The lock guards no data that a panic could leave half written.
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Returns the instance pointer stored on the effect, or fails if none was created.
pub(super) fn instance_mut<'a>(
    suites: &HostSuites,
    effect: OfxImageEffectHandle,
) -> Outcome<&'a mut Instance> {
    let props = effect_props(suites, effect)?;
    let data = props.get_pointer(OFX_PROP_INSTANCE_DATA, 0)?;
    if data.is_null() {
        return fail("effect has no instance data");
    }
    // SAFETY: the pointer was produced by `create_instance` as a `Box<Instance>` and is freed
    // only by `destroy_instance`. OFX runs at most one render per instance at a time
    // (kOfxImageEffectRenderInstanceSafe), so this is the only live reference.
    Ok(unsafe { &mut *data.cast::<Instance>() })
}

/// Allocates the instance and stores it on the effect (`CreateInstance`).
///
/// # Errors
///
/// Returns an error if Load did not store the suites or the host rejects the instance pointer;
/// the allocated instance is freed in that case.
pub fn create_instance(effect: OfxImageEffectHandle) -> HostResult<()> {
    let suites = stored_suites()?;
    let props = effect_props(&suites, effect)?;
    let instance = Box::into_raw(Box::new(Instance::default()));
    if let Err(error) = props.set_pointer(OFX_PROP_INSTANCE_DATA, 0, instance.cast::<c_void>()) {
        // SAFETY: the pointer was just created and the host never saw it; reclaim it.
        drop(unsafe { Box::from_raw(instance) });
        return Err(error);
    }
    Ok(())
}

/// Frees the instance stored on the effect (`DestroyInstance`). A null pointer is a no-op.
///
/// # Errors
///
/// Returns an error if Load did not store the suites or the host rejects the property read.
pub fn destroy_instance(effect: OfxImageEffectHandle) -> HostResult<()> {
    let suites = stored_suites()?;
    let props = effect_props(&suites, effect)?;
    let data = props.get_pointer(OFX_PROP_INSTANCE_DATA, 0)?;
    if data.is_null() {
        return Ok(());
    }
    props.set_pointer(OFX_PROP_INSTANCE_DATA, 0, core::ptr::null_mut())?;
    // SAFETY: the pointer came from `create_instance`, is cleared on the effect above so it
    // cannot be used again, and is freed exactly once.
    drop(unsafe { Box::from_raw(data.cast::<Instance>()) });
    Ok(())
}

/// Hardware tests of the renderer that the instances share.
#[cfg(test)]
mod tests {
    use super::*;

    /// Instances use one renderer, which is freed with the last of them.
    #[test]
    #[ignore = "requires an available hardware GPU"]
    fn hardware_instances_share_one_renderer_until_the_last_is_gone() {
        let settings = Settings::default();
        let (mut first, mut second) = (Instance::default(), Instance::default());
        assert!(first.renderer(&settings).is_ok());
        assert!(second.renderer(&settings).is_ok());
        let process = |instance: &Instance| {
            instance
                .renderer
                .as_ref()
                .map(|renderer| Arc::as_ptr(&renderer.process))
        };
        assert_eq!(process(&first), process(&second));
        let watch = Arc::downgrade(&first.renderer.as_ref().expect("created above").process);
        drop(first);
        assert!(watch.upgrade().is_some());
        drop(second);
        assert!(watch.upgrade().is_none());
    }
}
