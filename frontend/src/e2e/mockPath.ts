export async function join(...paths: string[]): Promise<string> {
  return paths.filter(Boolean).join('/')
}

export async function appDataDir(): Promise<string> {
  return '/e2e/data'
}

export async function appLogDir(): Promise<string> {
  return '/e2e/data/logs'
}

export async function homeDir(): Promise<string> {
  return '/e2e/home'
}

export async function dataDir(): Promise<string> {
  return '/e2e/data'
}
