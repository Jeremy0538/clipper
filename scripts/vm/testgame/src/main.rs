//! Fake game for the Clipper test VM. Usage: TestGame.exe [seconds] [--silent]
//! Shows a 1280x720 Direct3D 11 window whose background colour cycles and a white
//! square that moves, and plays a 440 Hz tone (left) / 660 Hz (right) in a loop.
#![windows_subsystem = "windows"]
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

const W: u32 = 1280;
const H: u32 = 720;

extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_DESTROY {
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(h, m, w, l) }
}

/// A stereo 16-bit WAV: 2 s of 440 Hz left, 660 Hz right (loops without a click).
fn tone() -> Vec<u8> {
    let rate = 44100u32;
    let n = rate * 2;
    let mut d = Vec::with_capacity(44 + n as usize * 4);
    let len = n * 4;
    d.extend(b"RIFF"); d.extend((36 + len).to_le_bytes()); d.extend(b"WAVEfmt ");
    d.extend(16u32.to_le_bytes()); d.extend(1u16.to_le_bytes()); d.extend(2u16.to_le_bytes());
    d.extend(rate.to_le_bytes()); d.extend((rate * 4).to_le_bytes()); d.extend(4u16.to_le_bytes());
    d.extend(16u16.to_le_bytes()); d.extend(b"data"); d.extend(len.to_le_bytes());
    for i in 0..n {
        let t = i as f32 / rate as f32;
        for f in [440.0f32, 660.0] {
            let s = (t * f * std::f32::consts::TAU).sin() * 0.4 * i16::MAX as f32;
            d.extend((s as i16).to_le_bytes());
        }
    }
    d
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let secs = args.iter().skip(1).find_map(|a| a.parse::<u64>().ok());
    let silent = args.iter().any(|a| a == "--silent");
    unsafe {
        let inst = GetModuleHandleW(None)?;
        let class = w!("ClipperTestGame");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst.into(), lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
        let mut r = RECT { left: 0, top: 0, right: W as i32, bottom: H as i32 };
        AdjustWindowRect(&mut r, WS_OVERLAPPEDWINDOW, false)?;
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), class, w!("Test Game"), WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            60, 60, r.right - r.left, r.bottom - r.top, None, None, Some(inst.into()), None)?;

        let desc = DXGI_SWAP_CHAIN_DESC {
            BufferDesc: DXGI_MODE_DESC { Width: W, Height: H, Format: DXGI_FORMAT_R8G8B8A8_UNORM, ..Default::default() },
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2, OutputWindow: hwnd, Windowed: TRUE,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD, ..Default::default()
        };
        let (mut sc, mut dev, mut ctx) = (None, None, None);
        D3D11CreateDeviceAndSwapChain(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_FLAG(0),
            None, D3D11_SDK_VERSION, Some(&desc), Some(&mut sc), Some(&mut dev), None, Some(&mut ctx))?;
        let (sc, dev, ctx): (IDXGISwapChain, ID3D11Device, ID3D11DeviceContext) = (sc.unwrap(), dev.unwrap(), ctx.unwrap());
        let ctx1: ID3D11DeviceContext1 = ctx.cast()?;

        let wav = tone();
        if !silent {
            let _ = PlaySoundW(PCWSTR(wav.as_ptr() as *const u16), None, SND_MEMORY | SND_ASYNC | SND_LOOP);
        }

        let start = Instant::now();
        let mut msg = MSG::default();
        loop {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    return Ok(());
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if secs.is_some_and(|s| start.elapsed() > Duration::from_secs(s)) {
                return Ok(());
            }
            let t = start.elapsed().as_secs_f32();
            let back: ID3D11Texture2D = sc.GetBuffer(0)?;
            let mut rtv = None;
            dev.CreateRenderTargetView(&back, None, Some(&mut rtv))?;
            let rtv = rtv.unwrap();
            let c = [(t * 0.7).sin() * 0.3 + 0.35, (t * 0.5 + 2.0).sin() * 0.3 + 0.35, (t * 0.3 + 4.0).sin() * 0.3 + 0.45, 1.0];
            ctx.ClearRenderTargetView(&rtv, &c);
            let x = ((t * 400.0) as i32) % (W as i32 - 160);
            let y = (((t * 1.3).sin() * 0.5 + 0.5) * (H as f32 - 160.0)) as i32;
            let sq = RECT { left: x, top: y, right: x + 160, bottom: y + 160 };
            ctx1.ClearView(&rtv, &[1.0, 1.0, 1.0, 1.0], Some(&[sq]));
            let _ = sc.Present(1, DXGI_PRESENT(0));
        }
    }
}
