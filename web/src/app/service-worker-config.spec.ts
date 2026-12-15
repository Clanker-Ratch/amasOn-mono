import { Config, Generator } from '@angular/service-worker/config';
import ngswConfig from '../../ngsw-config.json';

interface NavigationUrl {
  readonly positive: boolean;
  readonly regex: string;
}

/**
 * Builds the manifest the way `ng build` does and answers whether the service
 * worker would serve the Angular app for a navigation to `url`.
 */
async function servedByAngular(url: string): Promise<boolean> {
  const noFiles = {
    list: async () => [],
    read: async () => '',
    hash: async () => '',
    write: async () => undefined,
  };
  const manifest = (await new Generator(noFiles, '/').process(ngswConfig as Config)) as {
    navigationUrls: NavigationUrl[];
  };
  const matches = (positive: boolean) =>
    manifest.navigationUrls
      .filter((rule) => rule.positive === positive)
      .some((rule) => new RegExp(rule.regex).test(url));
  return matches(true) && !matches(false);
}

describe('service worker navigation', () => {
  it('leaves the public tracking page to the server', async () => {
    for (const url of ['/track', '/track/', '/track/index.html']) {
      expect(await servedByAngular(url), url).toBe(false);
    }
  });

  it('keeps serving the Angular routes, including ones that start like /track', async () => {
    for (const url of ['/app', '/app/tracking', '/driver', '/login', '/tracking']) {
      expect(await servedByAngular(url), url).toBe(true);
    }
  });
});
