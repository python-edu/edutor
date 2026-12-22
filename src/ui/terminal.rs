//! Single portable terminal adapter. Drop restores all modes on normal
//! return, errors and unwinding; no terminal codes in the editor core.
use crossterm::{
    cursor::{Hide, MoveTo, SetCursorStyle, Show},
    event::{
        DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
        EnableFocusChange, EnableMouseCapture,
    },
    execute, queue,
    style::{Attribute, Print, ResetColor, SetAttribute, SetBackgroundColor, SetForegroundColor},
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use edutor::{
    interaction::Mode,
    presentation::{
        frame::Screen,
        layout::Size,
        paint::{self, Canvas, Cursor, Op},
        theme::*,
    },
};
use std::io::{self, BufWriter, IsTerminal, Stdout, Write};

// The only conversion from shared theme values to terminal colors.
fn terminal_color(color: Rgb) -> crossterm::style::Color {
    crossterm::style::Color::Rgb {
        r: color.r,
        g: color.g,
        b: color.b,
    }
}

fn foreground(color: Rgb) -> SetForegroundColor {
    SetForegroundColor(terminal_color(color))
}

fn background(color: Rgb) -> SetBackgroundColor {
    SetBackgroundColor(terminal_color(color))
}

struct TerminalCanvas<'a>(&'a mut BufWriter<Stdout>);
impl Canvas for TerminalCanvas<'_> {
    fn apply(&mut self, op: Op<'_>) -> io::Result<()> {
        let out = &mut self.0;
        match op {
            Op::Position(x, y) => queue!(out, MoveTo(x as u16, y as u16)),
            Op::Foreground(color) => queue!(out, foreground(color)),
            Op::Background(color) => queue!(out, background(color)),
            Op::ClearLine => queue!(out, Clear(ClearType::UntilNewLine)),
            Op::Text(value) => queue!(out, Print(value)),
            Op::Bold(bold) => queue!(
                out,
                SetAttribute(if bold {
                    Attribute::Bold
                } else {
                    Attribute::NormalIntensity
                })
            ),
            Op::CursorShape(Cursor::Bar) => queue!(out, SetCursorStyle::SteadyBar),
            Op::CursorShape(Cursor::Block) => queue!(out, SetCursorStyle::SteadyBlock),
            Op::Hide => queue!(out, Hide),
            Op::Show => queue!(out, Show),
            Op::Reset => queue!(out, ResetColor),
        }
    }
}

pub(crate) struct Terminal {
    out: BufWriter<Stdout>,
    cursor_color: Option<Rgb>,
    kitty_window_marked: bool,
    #[cfg(unix)]
    keyboard_pushed: bool,
}

impl Terminal {
    pub fn enter() -> io::Result<Self> {
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            return Err(io::Error::other("Edutor needs an interactive terminal"));
        }
        terminal::enable_raw_mode()?;
        // Edutor owns its theme; caller environment must not silently disable it.
        crossterm::style::force_color_output(true);
        // Construct guard before fallible setup so partially applied modes
        // are cleaned up as well.
        let mut guard = Self {
            out: BufWriter::new(io::stdout()),
            cursor_color: None,
            kitty_window_marked: false,
            #[cfg(unix)]
            keyboard_pushed: false,
        };
        execute!(
            guard.out,
            EnterAlternateScreen,
            EnableMouseCapture,
            EnableBracketedPaste,
            EnableFocusChange,
            Hide
        )?;
        // Request extended events without a blocking capability query.
        // Compatible terminals push their keyboard mode; legacy terminals
        // ignore the private CSI sequence. Pop it when leaving the editor.
        #[cfg(unix)]
        {
            use crossterm::event::{
                KeyboardEnhancementFlags as Flags, PushKeyboardEnhancementFlags,
            };
            execute!(
                guard.out,
                PushKeyboardEnhancementFlags(
                    Flags::DISAMBIGUATE_ESCAPE_CODES
                        | Flags::REPORT_EVENT_TYPES
                        | Flags::REPORT_ALTERNATE_KEYS
                        | Flags::REPORT_ALL_KEYS_AS_ESCAPE_CODES
                )
            )?;
            guard.keyboard_pushed = true;
        }
        // Opt-in Kitty conditional mappings can hand specific conflicting
        // shortcuts to Edutor only while this terminal window runs Edutor.
        // No changes to the user's terminal configuration.
        if std::env::var_os("KITTY_WINDOW_ID").is_some() {
            guard.kitty_window_marked = true;
            write!(guard.out, "\x1b]1337;SetUserVar=edutor_active=MQ==\x07")?;
            guard.out.flush()?;
        }
        Ok(guard)
    }

    pub fn size() -> io::Result<Size> {
        let (width, height) = terminal::size()?;
        Ok(Size {
            width: usize::from(width),
            height: usize::from(height),
        })
    }

    pub fn draw(&mut self, screen: &Screen, size: Size) -> io::Result<()> {
        if size.width == 0 || size.height == 0 {
            return Ok(());
        }
        let out = &mut self.out;
        // OSC cursor color is presentation only; terminals without support
        // ignore it. Preserve Edu Dark's normal terminal bar cursor; other
        // themes need a contrasting cursor on their own backgrounds.
        let modal_color = screen.overlay_input.is_none()
            && matches!(screen.mode_span, Some((_, Mode::Normal | Mode::Visual)));
        let color = if modal_color { Some(screen.theme.active_filename) }
            else if screen.theme != EDU_DARK { Some(screen.theme.text) } else { None };
        if color != self.cursor_color {
            if let Some(color) = color {
                write!(out, "\x1b]12;#{:06X}\x1b\\", color.hex())?;
            } else {
                write!(out, "\x1b]112\x1b\\")?;
            }
            self.cursor_color = color;
        }
        paint::draw(&mut TerminalCanvas(out), screen, size)?;
        out.flush()
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        #[cfg(unix)]
        if self.keyboard_pushed {
            let _ = execute!(self.out, crossterm::event::PopKeyboardEnhancementFlags);
        }
        if self.kitty_window_marked {
            let _ = write!(self.out, "\x1b]1337;SetUserVar=edutor_active\x07");
        }
        if self.cursor_color.is_some() {
            let _ = write!(self.out, "\x1b]112\x1b\\");
        }
        let _ = execute!(
            self.out,
            SetCursorStyle::DefaultUserShape,
            ResetColor,
            Show,
            DisableBracketedPaste,
            DisableFocusChange,
            DisableMouseCapture,
            LeaveAlternateScreen
        );
        let _ = terminal::disable_raw_mode();
    }
}
