"""Exercise release preflight and publication without a Mac or Apple credentials."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

SCRIPT = Path(__file__).with_name('release.sh')

MOCK = '''#!/usr/bin/env python3
import json, os, pathlib, sys
name = pathlib.Path(sys.argv[0]).name
with open(os.environ['TEST_LOG'], 'a') as log:
    log.write(name + ' ' + ' '.join(sys.argv[1:]) + '\\n')
if name == 'plutil':
    print('0.4.0')
elif name == 'hdiutil':
    pathlib.Path(sys.argv[-1]).write_text('new image')
elif name == 'codesign' and os.environ.get('MOCK_CODESIGN_FAIL'):
    sys.exit(1)
elif name == 'xcrun':
    if sys.argv[1] == 'notarytool':
        if os.environ.get('MOCK_NOTARY_FAIL'):
            sys.exit(1)
        print(json.dumps({'status': os.environ.get('MOCK_NOTARY_STATUS', 'Accepted')}))
    elif os.environ.get('MOCK_STAPLE_FAIL'):
        sys.exit(1)
elif name == 'spctl' and os.environ.get('MOCK_ASSESS_FAIL'):
    sys.exit(1)
'''


class ReleaseTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        scripts = self.root / 'scripts'
        scripts.mkdir()
        shutil.copy(SCRIPT, scripts / 'release.sh')
        bundle = scripts / 'bundle.sh'
        bundle.write_text('#!/bin/sh\nmkdir -p dist/Aerogel.app/Contents\ntouch dist/Aerogel.app/Contents/Info.plist\ntouch bundled\n')
        bundle.chmod(0o755)
        self.bin = self.root / 'bin'
        self.bin.mkdir()
        for name in ('plutil', 'hdiutil', 'codesign', 'xcrun', 'spctl'):
            mock = self.bin / name
            mock.write_text(MOCK)
            mock.chmod(0o755)
        self.log = self.root / 'commands.log'
        self.dmg = self.root / 'dist/Aerogel-0.4.0.dmg'
        self.pending = self.root / 'dist/.Aerogel-0.4.0.dmg'

    def run_release(self, **changes):
        env = {**os.environ, 'PATH': f'{self.bin}:{os.environ["PATH"]}',
               'AEROGEL_HOST': 'call.example.com', 'SIGN_IDENTITY': 'Developer ID Application: Test',
               'NOTARY_PROFILE': 'test', 'TEST_LOG': str(self.log)}
        env.update(changes)
        return subprocess.run(['bash', str(self.root / 'scripts/release.sh')], cwd=self.root,
                              env=env, capture_output=True, text=True)

    def test_missing_credentials_fail_before_build(self):
        for missing in ('SIGN_IDENTITY', 'NOTARY_PROFILE', 'AEROGEL_HOST'):
            with self.subTest(missing=missing):
                result = self.run_release(**{missing: ''})
                self.assertNotEqual(result.returncode, 0)
                self.assertFalse((self.root / 'bundled').exists())
        for identity in ('-', 'Apple Development: Test'):
            with self.subTest(identity=identity):
                self.assertNotEqual(self.run_release(SIGN_IDENTITY=identity).returncode, 0)
                self.assertFalse((self.root / 'bundled').exists())

    def test_only_accepted_notarization_publishes(self):
        for status in ('Invalid', 'In Progress'):
            with self.subTest(status=status):
                self.dmg.parent.mkdir(exist_ok=True)
                self.dmg.write_text('previous release')
                result = self.run_release(MOCK_NOTARY_STATUS=status)
                self.assertNotEqual(result.returncode, 0, result.stderr)
                self.assertEqual(self.dmg.read_text(), 'previous release')
                self.assertFalse(self.pending.exists())
                self.assertNotIn('stapler', self.log.read_text())
                self.log.unlink()

    def test_failed_signing_upload_stapling_or_assessment_never_publishes(self):
        self.dmg.parent.mkdir(exist_ok=True)
        self.dmg.write_text('previous release')
        for failure in ('MOCK_CODESIGN_FAIL', 'MOCK_NOTARY_FAIL', 'MOCK_STAPLE_FAIL', 'MOCK_ASSESS_FAIL'):
            with self.subTest(failure=failure):
                result = self.run_release(**{failure: '1'})
                self.assertNotEqual(result.returncode, 0, result.stderr)
                self.assertEqual(self.dmg.read_text(), 'previous release')
                self.assertFalse(self.pending.exists())
                self.log.unlink()

    def test_accepted_signed_and_assessed_image_is_published(self):
        result = self.run_release()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.dmg.read_text(), 'new image')
        self.assertFalse(self.pending.exists())
        commands = self.log.read_text()
        self.assertIn('codesign --verify --strict', commands)
        self.assertIn('notarytool submit', commands)
        self.assertIn('stapler staple', commands)
        self.assertIn('spctl --assess', commands)


if __name__ == '__main__':
    unittest.main()
