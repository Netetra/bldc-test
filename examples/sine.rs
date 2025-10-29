#![no_main]
#![no_std]

use core::{cell::RefCell, f32::consts::PI, ops::Deref, u16};

use cortex_m::interrupt::{enable, Mutex};
use defmt::info;
use heapless::Deque;
#[allow(unused_imports)]
use micromath::F32Ext;

use defmt_rtt as _;
use panic_probe as _;

use cortex_m_rt::entry;
use stm32f4xx_hal::{
    interrupt,
    pac::{self, NVIC, TIM1},
    prelude::*,
    rcc,
    timer::{CenterAlignedMode, Event, Flag, PwmChannel, PwmHzManager},
};

const BUFFER_MAX_SIZE: usize = 500;
static MAX_DUTY: Mutex<RefCell<u16>> = Mutex::new(RefCell::new(0));
static CH1_BUFFER: Mutex<RefCell<Deque<u16, BUFFER_MAX_SIZE>>> =
    Mutex::new(RefCell::new(Deque::new()));
static CH2_BUFFER: Mutex<RefCell<Deque<u16, BUFFER_MAX_SIZE>>> =
    Mutex::new(RefCell::new(Deque::new()));
static CH3_BUFFER: Mutex<RefCell<Deque<u16, BUFFER_MAX_SIZE>>> =
    Mutex::new(RefCell::new(Deque::new()));
static PWM_MANAGER: Mutex<RefCell<Option<PwmHzManager<TIM1>>>> = Mutex::new(RefCell::new(None));
static PWM_CH1: Mutex<RefCell<Option<PwmChannel<TIM1, 0>>>> = Mutex::new(RefCell::new(None));
static PWM_CH2: Mutex<RefCell<Option<PwmChannel<TIM1, 1>>>> = Mutex::new(RefCell::new(None));
static PWM_CH3: Mutex<RefCell<Option<PwmChannel<TIM1, 2>>>> = Mutex::new(RefCell::new(None));

#[allow(clippy::empty_loop)]
#[entry]
fn main() -> ! {
    let dp = pac::Peripherals::take().unwrap();
    let cp = cortex_m::Peripherals::take().unwrap();
    let mut rcc = dp
        .RCC
        .constrain()
        .freeze(rcc::Config::hsi().sysclk(120.MHz()));

    info!("System: {}MHz", rcc.clocks.sysclk().to_MHz());
    info!("HCLK: {}MHz", rcc.clocks.hclk().to_MHz());
    info!(
        "APB1: {}MHz, Timers: {}MHz",
        rcc.clocks.pclk1().to_MHz(),
        rcc.clocks.timclk1().to_MHz()
    );
    info!(
        "APB2: {}MHz, Timers: {}MHz",
        rcc.clocks.pclk2().to_MHz(),
        rcc.clocks.timclk2().to_MHz()
    );

    let mut delay = cp.SYST.delay(&rcc.clocks);
    let gpioa = dp.GPIOA.split(&mut rcc);

    let timer = dp.TIM1;
    let (mut manager, (ch1, ch2, ch3, _)) = timer.pwm_hz(500.Hz(), &mut rcc);
    manager.set_cms(CenterAlignedMode::CenterAligned3);
    info!("PWM max duty: {}", manager.get_max_duty());
    let mut ch1 = ch1.with(gpioa.pa8);
    let mut ch2 = ch2.with(gpioa.pa9);
    let mut ch3 = ch3.with(gpioa.pa10);
    ch1.enable();
    ch2.enable();
    ch3.enable();

    cortex_m::interrupt::free(|cs| {
        MAX_DUTY.borrow(cs).replace(ch1.get_max_duty());

        PWM_MANAGER.borrow(cs).replace(Some(manager));
        PWM_CH1.borrow(cs).replace(Some(ch1));
        PWM_CH2.borrow(cs).replace(Some(ch2));
        PWM_CH3.borrow(cs).replace(Some(ch3));

        let mut ch1_buf = CH1_BUFFER.borrow(cs).borrow_mut();
        for i in 0..BUFFER_MAX_SIZE {
            let item = (*MAX_DUTY.borrow(cs).borrow().deref() as f32 / 2. - 20.)
                * (((360. / BUFFER_MAX_SIZE as f32) * i as f32).sin() + 1.);
            ch1_buf.push_back(item as u16).unwrap();
        }

        let mut ch2_buf = CH2_BUFFER.borrow(cs).borrow_mut();
        for i in 0..BUFFER_MAX_SIZE {
            let item = (*MAX_DUTY.borrow(cs).borrow().deref() as f32 / 2. - 20.)
                * (((360. / BUFFER_MAX_SIZE as f32) * i as f32 + (PI * 2. / 3.)).sin() + 1.);
            ch2_buf.push_back(item as u16).unwrap();
        }

        let mut ch3_buf = CH3_BUFFER.borrow(cs).borrow_mut();
        for i in 0..BUFFER_MAX_SIZE {
            let item = (*MAX_DUTY.borrow(cs).borrow().deref() as f32 / 2. - 20.)
                * (((360. / BUFFER_MAX_SIZE as f32) * i as f32 + (PI * 4. / 3.)).sin() + 1.);
            ch3_buf.push_back(item as u16).unwrap();
        }

        let mut pwm_manager = PWM_MANAGER.borrow(cs).borrow_mut();
        pwm_manager.as_mut().unwrap().listen(Event::Update);
    });

    unsafe {
        NVIC::unmask(interrupt::TIM1_UP_TIM10);
    }

    loop {
        delay.delay_ms(1000);
    }
}

#[interrupt]
fn TIM1_UP_TIM10() {
    cortex_m::interrupt::free(|cs| {
        let mut ch1_buf = CH1_BUFFER.borrow(cs).borrow_mut();
        let mut ch2_buf = CH2_BUFFER.borrow(cs).borrow_mut();
        let mut ch3_buf = CH3_BUFFER.borrow(cs).borrow_mut();

        let ch1_duty = ch1_buf.pop_front().unwrap();
        let ch2_duty = ch2_buf.pop_front().unwrap();
        let ch3_duty = ch3_buf.pop_front().unwrap();

        let mut ch1 = PWM_CH1.borrow(cs).borrow_mut();
        let mut ch2 = PWM_CH2.borrow(cs).borrow_mut();
        let mut ch3 = PWM_CH3.borrow(cs).borrow_mut();

        ch1.as_mut().unwrap().set_duty(ch1_duty);
        ch2.as_mut().unwrap().set_duty(ch2_duty);
        ch3.as_mut().unwrap().set_duty(ch3_duty);

        ch1_buf.push_back(ch1_duty).unwrap();
        ch2_buf.push_back(ch2_duty).unwrap();
        ch3_buf.push_back(ch3_duty).unwrap();

        let mut pwm_manager = PWM_MANAGER.borrow(cs).borrow_mut();
        pwm_manager.as_mut().unwrap().clear_flags(Flag::Update);
    });
}
