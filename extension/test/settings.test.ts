import { describe, expect, it } from 'vitest';
import { saveToken, tokenFor } from '../src/lib/settings';

describe('API tokens are kept per Lima address', () => {
  it('never gives one address the token of another', async () => {
    await saveToken('http://one.test:6767', 'lima_one');
    await saveToken('http://two.test:6767', 'lima_two');
    expect(await tokenFor('http://one.test:6767')).toBe('lima_one');
    expect(await tokenFor('http://two.test:6767')).toBe('lima_two');
    expect(await tokenFor('http://three.test:6767')).toBeNull();
  });

  it('forgets the token when it is saved empty', async () => {
    await saveToken('http://one.test:6767', 'lima_one');
    await saveToken('http://one.test:6767', '');
    expect(await tokenFor('http://one.test:6767')).toBeNull();
  });
});
