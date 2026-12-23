// Counts the compute passes of a submission that ran to their end. The dispatch runs last in each pass, so a pass that
// the system aborts leaves the count short: Metal reports an aborted command buffer to wgpu as completed.
@group(0) @binding(0) var<storage, read_write> finished_passes: atomic<u32>;

@compute @workgroup_size(1)
fn mark_pass() {
    atomicAdd(&finished_passes, 1u);
}
