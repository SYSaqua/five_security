//! An idle thread costs nothing (fivem `ScriptHost.cpp:126-136`).

use super::ast::File;
use super::{At, tick};
use crate::{Finding, Severity};

/// Natives whose docs speak of calling them every frame (natives repo `c00e0ed`).
const EVERY_FRAME: &[&str] = &[
    "AdjustNextPosSizeAsNormalized_16_9",
    "DisablePlayerFiring",
    "DisablePlayerVehicleRewards",
    "DisplayPlayerNameTagsOnBlips",
    "FreezeMicrophone",
    "GenerateDirectionsToCoord",
    "GetFrameCount",
    "GetMouseEvent",
    "HasMenuLayoutChangedEventOccurred",
    "HudWeaponWheelIgnoreSelection",
    "InvalidateIdleCam",
    "InvalidateVehicleIdleCam",
    "IsHelpMessageBeingDisplayed",
    "NetworkResurrectLocalPlayer",
    "PassKeyboardInputToScaleform",
    "RemoveMultiplayerHudCash",
    "SetAudioSpecialEffectMode",
    "SetCamDofStrength",
    "SetCamUseShallowDofMode",
    "SetDrawOrigin",
    "SetEntityLocallyInvisible",
    "SetEntityLocallyVisible",
    "SetEntityNoCollisionEntity",
    "SetFloatingHelpTextStyle",
    "SetMinimapGolfCourse",
    "SetPedCanPlayAmbientIdles",
    "SetPedCapsule",
    "SetPedEmissiveIntensity",
    "SetPlaneTurbulenceMultiplier",
    "SetPlayerCanDoDriveBy",
    "SetPlayerMayNotEnterAnyVehicle",
    "SetRunSprintMultiplierForPlayer",
    "SetSpecialFlightModeAllowed",
    "SetSpecialFlightModeTargetRatio",
    "SetSwimMultiplierForPlayer",
    "SetUseHiDof",
    "SetUseIslandMap",
    "SetVehicleActAsIfHighSpeedForFragSmashing",
    "SetVehicleCheatPowerIncrease",
    "SetVehicleFrictionOverride",
    "SetWarningMessage",
    "SetWarningMessageWithHeaderExtended",
    "SetWeaponDamageModifier",
    "SimulatePlayerInputGait",
    "StopGameplayCamShaking",
    "TakeControlOfFrontend",
    "Timestep",
    // ESX helpers that end in EndTextCommandDisplayHelp or DisplayHelpTextThisFrame (es_extended `ui/notifications.lua`).
    "ShowHelpNotification",
    "ShowFloatingHelpNotification",
];

pub fn check(file: &File, at: &At, out: &mut Vec<Finding>) {
    for l in file.loops.iter().filter(|l| l.endless() && l.every_tick(tick(at.file))) {
        let frame: Vec<bool> = l
            .calls
            .iter()
            .filter(|&&(i, _)| frame_work(file.sites[i].method()) || file.functions.contains(file.sites[i].method()))
            .map(|&(_, under_if)| under_if)
            .collect();
        let (severity, key) = if !at.file.client {
            (Severity::Low, "perf02.server")
        } else if frame.is_empty() {
            (Severity::Low, "perf02.idle")
        } else if frame.iter().all(|&under_if| under_if) {
            (Severity::Info, "perf02.gated")
        } else {
            continue;
        };
        out.push(at.finding("PERF-02", severity, l.byte, key));
    }
}

fn frame_work(method: &str) -> bool {
    method.contains("ThisFrame")
        || method.contains("ThisUpdate")
        || ["Draw", "DisableControl", "DisableAllControl", "EnableControl", "IsControl", "IsDisabledControl", "EndTextCommandDisplay"]
            .iter()
            .any(|p| method.starts_with(p))
        || EVERY_FRAME.contains(&method)
}
