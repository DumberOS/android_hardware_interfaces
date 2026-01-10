/*
 * Copyright (C) 2023 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *      http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */
//! This module implements the ILights AIDL interface.

use std::collections::HashMap;
use std::sync::Mutex;
use std::cmp;

use log::info;

use android_hardware_light::aidl::android::hardware::light::{
    HwLight::HwLight, HwLightState::HwLightState, ILights::ILights, LightType::LightType,
};

use binder::{ExceptionCode, Interface, Status};


struct Light {
    hw_light: HwLight,
    state: u8,
}

/// Defined so we can implement the ILights AIDL interface.
pub struct LightsService {
    lights: Mutex<HashMap<i32, Light>>,
}

impl Interface for LightsService {}

impl LightsService {
    fn new(hw_lights: impl IntoIterator<Item = HwLight>) -> Self {
        let mut lights_map = HashMap::new();

        for hw_light in hw_lights {
            lights_map.insert(hw_light.id, Light { hw_light, state: Default::default() });
        }

        Self { lights: Mutex::new(lights_map) }
    }
}

use std::fs;
use std::io::Write;

const KEYPAD_BACKLIGHT_PATH: &str = "/sys/class/leds/mt6370_pmu_led1/brightness";
const KEYPAD_BACKLIGHT_PATH2: &str = "/proc/gpio3";
const KEYPAD_BACKLIGHT_PATH3: &str = "/sys/class/leds/button-backlight/brightness";
const SCREEN_BACKLIGHT_PATH: &str = "/sys/class/leds/lcd-backlight/brightness";

fn compute_brightness(color: i32) -> u8 {
    // Extract 8-bit red, green, blue components
    let red   = ((color >> 16) & 0x00FF) as u32;
    let green = ((color >> 8)  & 0x00FF) as u32;
    let blue  =  (color        & 0x00FF) as u32;

    // Apply weighted sum and shift down by 8 bits
    let sum = 77u32.wrapping_mul(red)
            + 150u32.wrapping_mul(green)
            + 29u32.wrapping_mul(blue);

    // Right-shift by 8 (divide by 256)
    let brightness = sum >> 8;

    // Truncate to u8
    brightness as u8
}

fn write_led_value(path: &str, value: u8) {
    if let Ok(mut file) = fs::OpenOptions::new().write(true).open(path) {
        let _ = write!(file, "{}", value);
    } else {
        log::warn!("Failed to open keypad backlight path: {}", path);
    }
}

fn write_screen_backlight(value: u8) {
    write_led_value(SCREEN_BACKLIGHT_PATH, value);
}

fn write_key_backlight(value: u8) {
    write_led_value(KEYPAD_BACKLIGHT_PATH, if value > 0 { 6 } else { 0 });
    write_led_value(KEYPAD_BACKLIGHT_PATH2, if value > 0 { 1 } else { 0 });
    write_led_value(KEYPAD_BACKLIGHT_PATH3, if value > 0 { 1 } else { 0 });
}

impl Default for LightsService {
    fn default() -> Self {
        let lights = vec![
            HwLight { id: 1, ordinal: 1, r#type: LightType::BACKLIGHT },
            HwLight { id: 2, ordinal: 2, r#type: LightType::NOTIFICATIONS },
            HwLight { id: 3, ordinal: 3, r#type: LightType::KEYBOARD },
        ];
        Self::new(lights)
    }
}

impl ILights for LightsService {
    fn setLightState(&self, id: i32, state: &HwLightState) -> binder::Result<()> {
        info!("Lights setting state for id={} to color {:x}", id, state.color);
        let mut states = self.lights.lock().unwrap();
        if let Some(light) = states.get_mut(&id) {
            let brightness = compute_brightness(state.color);
            light.state = brightness;
            if light.hw_light.r#type == LightType::BACKLIGHT {
                write_screen_backlight(brightness);
            } else {
                let mut key_brightness = 0;
                for (id, state) in states.iter() {
                    if *id == 2 || *id == 3 {
                        key_brightness = cmp::max(key_brightness, state.state);
                    }
                }
                write_key_backlight(key_brightness);
            }
            Ok(())
        } else {
            Err(Status::new_exception(ExceptionCode::UNSUPPORTED_OPERATION, None))
        }
    }
    fn getLights(&self) -> binder::Result<Vec<HwLight>> {
        info!("Lights reporting supported lights");
        Ok(self.lights.lock().unwrap().values().map(|light| light.hw_light).collect())
    }
}
