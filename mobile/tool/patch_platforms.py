"""Réglages Android et iOS appliqués après `flutter create`."""
import pathlib
import plistlib
import re

ROOT = pathlib.Path(__file__).resolve().parent.parent

DEEP_LINK = """    <intent-filter>
                <action android:name="android.intent.action.VIEW"/>
                <category android:name="android.intent.category.DEFAULT"/>
                <category android:name="android.intent.category.BROWSABLE"/>
                <data android:scheme="etontine" android:host="app"/>
            </intent-filter>
        </activity>"""


def patch_main_manifest(text: str) -> str:
    if "android.permission.INTERNET" not in text:
        text = text.replace(
            "<application",
            '<uses-permission android:name="android.permission.INTERNET"/>\n    <application',
            1,
        )
    if "android:allowBackup" not in text:
        text = text.replace("<application", '<application\n        android:allowBackup="false"', 1)
    text = re.sub(r'android:label="[^"]*"', 'android:label="E-Tontine"', text, count=1)
    if 'android:scheme="etontine"' not in text:
        assert "</activity>" in text, "MainActivity introuvable dans le manifeste"
        text = text.replace("</activity>", DEEP_LINK, 1)
    return text


def patch_debug_manifest(text: str) -> str:
    # HTTP en clair uniquement pour le développement local, jamais en release.
    if "usesCleartextTraffic" not in text:
        text = text.replace(
            "</manifest>",
            '    <application android:usesCleartextTraffic="true"/>\n</manifest>',
        )
    return text


def patch_plist(data: dict) -> dict:
    data["CFBundleDisplayName"] = "E-Tontine"
    data["NSPhotoLibraryUsageDescription"] = "Joindre une photo comme preuve à un litige."
    data["CFBundleURLTypes"] = [{"CFBundleURLName": "sn.etontine", "CFBundleURLSchemes": ["etontine"]}]
    return data


def main() -> None:
    for name, patch in (("main", patch_main_manifest), ("debug", patch_debug_manifest)):
        path = ROOT / "android" / "app" / "src" / name / "AndroidManifest.xml"
        path.write_text(patch(path.read_text(encoding="utf-8")), encoding="utf-8")
    plist = ROOT / "ios" / "Runner" / "Info.plist"
    if plist.exists():
        with plist.open("rb") as handle:
            data = plistlib.load(handle)
        with plist.open("wb") as handle:
            plistlib.dump(patch_plist(data), handle)


if __name__ == "__main__":
    main()
