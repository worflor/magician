//! A step allocates nothing. Counting the allocator takes `unsafe`, which the library itself forbids.
#![allow(unsafe_code)]

use cuet::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

struct Counting;

// SAFETY: every call goes to the system allocator unchanged; only this thread's count is added to.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = ALLOCATIONS.try_with(|n| n.set(n.get() + 1));
        // SAFETY: the caller's layout, passed on.
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the pointer came from `alloc` above, so from the system allocator.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[test]
fn a_step_allocates_nothing() {
    let mut director = CueT::new();
    director.arena.count = MAX_ENTITIES;
    for (i, e) in director.arena.entities.iter_mut().enumerate() {
        *e = Entity { active: true, pos: Vec3::new(150.0 * i as f32, 90.0, 0.0), threat: 0.5, priority: 0.5, visibility: 1.0, ..Default::default() };
    }
    let mut input = StepInput::default();
    input.obstacles[0] = Obstacle::vertical_cylinder((400.0, 30.0), 0.0, 200.0, 40.0);
    input.obstacles[1] = Obstacle::aabb_slab(Vec3::new(900.0, -60.0, 0.0), Vec3::new(960.0, 200.0, 300.0));
    input.obstacle_count = 2;
    let before = ALLOCATIONS.with(Cell::get);
    for t in 0..10_000u32 {
        let along = (t % 640) as f32 * 4.0;
        input.hero_pos = Vec3::new(along, (along / 90.0).sin() * 40.0, 0.0);
        input.hero_vel = Vec3::new(256.0, 0.0, 0.0);
        input.mode = match t / 1000 % 5 {
            0 => DirectorialMode::Universal,
            1 => DirectorialMode::IndividualSkill,
            2 => DirectorialMode::TacticalMacro,
            3 => DirectorialMode::CinematicDrama,
            _ => DirectorialMode::ContinuityClarity,
        };
        assert!(director.step(&input).cam_pos.is_finite());
    }
    assert_eq!(ALLOCATIONS.with(Cell::get) - before, 0);
}
