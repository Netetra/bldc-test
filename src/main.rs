#![no_main]
#![no_std]

use defmt::info;
#[allow(unused_imports)]
use micromath::F32Ext;

use defmt_rtt as _;
use panic_probe as _;

use cortex_m_rt::entry;
use stm32f4xx_hal::{
    adc::{
        config::{AdcConfig, Resolution, SampleTime, Scan},
        Adc,
    },
    hal::{digital::OutputPin, pwm},
    pac::{self},
    prelude::*,
    rcc,
    timer::CenterAlignedMode,
};

#[allow(clippy::empty_loop)]
#[entry]
fn main() -> ! {
    let dp = pac::Peripherals::take().unwrap();
    let _cp = cortex_m::Peripherals::take().unwrap();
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

    // let mut delay = cp.SYST.delay(&rcc.clocks);
    let gpioa = dp.GPIOA.split(&mut rcc);
    let gpiob = dp.GPIOB.split(&mut rcc);

    let mut adc = Adc::new(
        dp.ADC1,
        true,
        AdcConfig::default().scan(Scan::Enabled),
        &mut rcc,
    );
    adc.set_resolution(Resolution::Eight);
    let adc_pin = gpiob.pb0.into_analog();
    adc.enable();

    let timer = dp.TIM1;
    let (mut manager, (ch1, ch2, ch3, _)) = timer.pwm_hz(10.kHz(), &mut rcc);
    manager.set_cms(CenterAlignedMode::EdgeAligned);
    let max_duty = manager.get_max_duty();
    info!("PWM max duty: {}", max_duty);
    let mut u_in = ch1.with(gpioa.pa8);
    let mut v_in = ch2.with(gpioa.pa9);
    let mut w_in = ch3.with(gpioa.pa10);
    u_in.enable();
    v_in.enable();
    w_in.enable();

    let u_sd = gpioa.pa0.into_push_pull_output();
    let v_sd = gpioa.pa1.into_push_pull_output();
    let w_sd = gpioa.pa4.into_push_pull_output();

    let mut u = Ir2302::new(u_in, u_sd);
    let mut v = Ir2302::new(v_in, v_sd);
    let mut w = Ir2302::new(w_in, w_sd);

    let a = gpioa.pa5.into_input();
    let b = gpioa.pa6.into_input();
    let c = gpioa.pa7.into_input();

    let velocity_max = 128;

    loop {
        let velocity = adc.convert(&adc_pin, SampleTime::Cycles_56) as i32 - 128;
        if velocity > 0 {
            let duty = (max_duty as f32 * (velocity as f32 / velocity_max as f32)) as u16;
            match (a.is_high(), b.is_high(), c.is_high()) {
                (true, false, false) => {
                    u.set_high(duty);
                    v.set_hiz();
                    w.set_low();
                }
                (true, true, false) => {
                    u.set_hiz();
                    v.set_high(duty);
                    w.set_low();
                }
                (false, true, false) => {
                    u.set_low();
                    v.set_high(duty);
                    w.set_hiz();
                }
                (false, true, true) => {
                    u.set_low();
                    v.set_hiz();
                    w.set_high(duty);
                }
                (false, false, true) => {
                    u.set_hiz();
                    v.set_low();
                    w.set_high(duty);
                }
                (true, false, true) => {
                    u.set_high(duty);
                    v.set_low();
                    w.set_hiz();
                }
                _ => {}
            }
        } else {
            let duty = (max_duty as f32 * ((velocity * -1) as f32 / velocity_max as f32)) as u16;
            match (a.is_high(), b.is_high(), c.is_high()) {
                (false, true, true) => {
                    u.set_high(duty);
                    v.set_hiz();
                    w.set_low();
                }
                (false, false, true) => {
                    u.set_hiz();
                    v.set_high(duty);
                    w.set_low();
                }
                (true, false, true) => {
                    u.set_low();
                    v.set_high(duty);
                    w.set_hiz();
                }
                (true, false, false) => {
                    u.set_low();
                    v.set_hiz();
                    w.set_high(duty);
                }
                (true, true, false) => {
                    u.set_hiz();
                    v.set_low();
                    w.set_high(duty);
                }
                (false, true, false) => {
                    u.set_high(duty);
                    v.set_low();
                    w.set_hiz();
                }
                _ => {}
            }
        }
    }
}

struct Ir2302<Pin: OutputPin, PWM: pwm::SetDutyCycle> {
    in_pin: PWM,
    sd_pin: Pin,
}

impl<Pin: OutputPin, PWM: pwm::SetDutyCycle> Ir2302<Pin, PWM> {
    fn new(in_pin: PWM, sd_pin: Pin) -> Self {
        Self {
            in_pin: in_pin,
            sd_pin: sd_pin,
        }
    }
    fn set_high(&mut self, duty: u16) {
        self.in_pin.set_duty_cycle(duty).unwrap();
        self.sd_pin.set_high().unwrap();
    }
    fn set_low(&mut self) {
        self.in_pin.set_duty_cycle(0).unwrap();
        self.sd_pin.set_high().unwrap();
    }
    fn set_hiz(&mut self) {
        self.in_pin.set_duty_cycle(0).unwrap();
        self.sd_pin.set_low().unwrap();
    }
}
