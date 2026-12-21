#![windows_subsystem = "windows"]

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;
use windows_animation::*;
use windows_canvas::*;
use windows_time::DateTime;
use windows_ui::canvas::{CanvasContext, canvas};
use windows_ui::{Application, Component, Context, Element, ViewContext};

struct Resources {
    style: StrokeStyle,
    brush: Brush,
    target: Bitmap,
    shadow: Effect,
}

struct Startup {
    manager: Manager,
    variable: Variable,
    start: Instant,
    second: f32,
    minute: f32,
    hour: f32,
}

struct Clock {
    resources: Rc<RefCell<Option<Resources>>>,
    startup: Rc<Startup>,
}

impl Clock {
    fn new() -> Result<Self> {
        let manager = Manager::new()?;
        let library = TransitionLibrary::new()?;
        let variable = manager.create_variable(0.0)?;
        let transition = library.accelerate_decelerate(5.0, 1.0, 0.2, 0.8)?;
        manager.schedule_transition(&variable, &transition, 0.0)?;
        manager.update(0.0)?;
        let (second, minute, hour) = angles_now();
        Ok(Self {
            resources: Rc::new(RefCell::new(None)),
            startup: Rc::new(Startup {
                manager,
                variable,
                start: Instant::now(),
                second,
                minute,
                hour,
            }),
        })
    }
}

impl Component for Clock {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Context<Self>) {}

    fn view(&self, _: &mut ViewContext<Self>) -> Element {
        let resources = Rc::clone(&self.resources);
        let startup = Rc::clone(&self.startup);
        canvas(move |ctx| {
            ctx.clear(ColorF::WHITE);
            if ctx.surface_changed() {
                let style = ctx.device().create_stroke_style(
                    &StrokeStyleBuilder::new()
                        .start_cap(CapStyle::Round)
                        .end_cap(CapStyle::Triangle),
                )?;
                let brush = ctx.create_solid_brush(ColorF::new(0.92, 0.38, 0.208, 0.8))?;
                let target = ctx.create_bitmap_target()?;
                let shadow = ctx.create_shadow(&target)?;
                *resources.borrow_mut() = Some(Resources {
                    style,
                    brush,
                    target,
                    shadow,
                });
            }
            let resources = resources.borrow();
            let resources = resources.as_ref().unwrap();
            startup
                .manager
                .update(ctx.now().duration_since(startup.start).as_secs_f64())?;
            let swing = startup.variable.value()? as f32;
            ctx.with_target(&resources.target, || {
                ctx.clear(ColorF::TRANSPARENT);
                draw_clock(ctx, &resources.brush, &resources.style, swing, &startup);
            });
            ctx.with_transform(&Matrix3x2::translation(5.0, 5.0), || {
                ctx.draw_effect(&resources.shadow);
            });
            ctx.draw_image(&resources.target);
            ctx.request_frame();
            Ok(())
        })
        .into()
    }
}

fn draw_clock(
    ctx: &CanvasContext,
    brush: &Brush,
    style: &StrokeStyle,
    swing: f32,
    startup: &Startup,
) {
    let radius = ctx.width().min(ctx.height()).max(200.0) / 2.0 - 50.0;
    let translation = Matrix3x2::translation(ctx.width() / 2.0, ctx.height() / 2.0);
    ctx.with_transform(&translation, || {
        ctx.draw_ellipse(
            &Ellipse::circle(Vector2::zero(), radius),
            brush,
            radius / 20.0,
        );
    });
    let (mut second, mut minute, mut hour) = angles_now();
    if swing < 1.0 {
        if startup.second > second {
            second += 360.0;
        }
        if startup.minute > minute {
            minute += 360.0;
        }
        if startup.hour > hour {
            hour += 360.0;
        }
        second *= swing;
        minute *= swing;
        hour *= swing;
    }
    for (angle, length, width) in [
        (second, radius * 0.75, radius / 25.0),
        (minute, radius * 0.75, radius / 15.0),
        (hour, radius * 0.5, radius / 10.0),
    ] {
        ctx.with_transform(&(Matrix3x2::rotation(angle) * translation), || {
            ctx.draw_line_styled(
                Vector2::zero(),
                Vector2::new(0.0, -length),
                brush,
                width,
                style,
            );
        });
    }
}

fn angles_now() -> (f32, f32, f32) {
    let t = DateTime::now().to_local();
    let second = (t.second() as f32 + t.milliseconds() as f32 / 1000.0) * 6.0;
    let minute = t.minute() as f32 * 6.0 + second / 60.0;
    let hour = (t.hour() % 12) as f32 * 30.0 + minute / 12.0;
    (second, minute, hour)
}

fn main() -> Result<()> {
    let _apartment = windows_core::init_sta()?;
    Application::new("Clock")
        .size(600.0, 600.0)
        .run(Clock::new()?)
}
