import { test } from 'node:test';
import assert from 'node:assert/strict';
import { appearanceStyle, validColor } from '../src/appearance.ts';

test('custom appearance supports solid and gradient while leaving original theme alone', () => {
  const base = { appearance_style: 'default', appearance_color: '#3366ff', appearance_color_end: '#ff44aa' };
  assert.deepEqual(appearanceStyle(base), {});
  assert.equal(appearanceStyle({...base, appearance_style:'solid'})['--vt-personal-fill'], '#3366ff');
  assert.equal(appearanceStyle({...base, appearance_style:'gradient'})['--vt-personal-fill'], 'linear-gradient(115deg, #3366ff, #ff44aa)');
});
test('invalid persisted colors cannot be injected into interface styles', () => {
  assert.equal(validColor('url(https://example.com)'), false);
  assert.equal(validColor('#ffffff'), true);
  assert.equal(appearanceStyle({appearance_style:'solid', appearance_color:'red;display:none'})['--vt-personal-fill'], '#16843b');
});
