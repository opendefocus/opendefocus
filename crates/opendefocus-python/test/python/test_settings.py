"""Tests that the typed settings match the renderer and read back from dicts."""

import json

import opendefocus
import pytest
from opendefocus.settings import CameraData, Quality, Settings, WorldUnit


def test_defaults_match_the_renderer() -> None:
    """The dataclass defaults equal the renderer's, so the two cannot drift apart."""
    assert Settings().to_dict() == opendefocus.default_settings()


def test_json_round_trip_keeps_types() -> None:
    """Settings survive a JSON round trip with their enums and nested camera intact."""
    settings = Settings()
    settings.render.quality = Quality.ACCURATE
    camera = CameraData(world_unit=WorldUnit.CM)
    settings.defocus.circle_of_confusion.camera_data = camera
    restored = Settings.from_dict(json.loads(json.dumps(settings.to_dict())))
    assert restored == settings
    assert restored.render.quality is Quality.ACCURATE


def test_unified_is_the_default_and_fast_its_former_name() -> None:
    """Both qualities default to Unified, and `Quality.FAST` still names it."""
    render = Settings().render
    assert render.quality is Quality.UNIFIED
    assert render.farm_quality is Quality.UNIFIED
    assert Quality.FAST is Quality.UNIFIED


def test_missing_keys_keep_defaults() -> None:
    """`from_dict` keeps the defaults for keys the dict leaves out."""
    settings = Settings.from_dict({"defocus": {"circle_of_confusion": {"size": 20.0}}})
    expected = Settings()
    expected.defocus.circle_of_confusion.size = 20.0
    assert settings == expected


def test_unknown_key_is_rejected() -> None:
    """`from_dict` rejects a key that the settings do not have."""
    with pytest.raises(TypeError, match="radius"):
        Settings.from_dict({"defocus": {"radius": 3}})
