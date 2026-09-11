/** Windows-portable relative paths; prevents ADS, devices and normalized-name collisions. */
export function assertRelativeKey(key: string): void {
  if (
    !key ||
    key.length > 30000 ||
    key.includes('\\') ||
    key.startsWith('/') ||
    key
      .split('/')
      .some(
        (part) =>
          !part ||
          part === '.' ||
          part === '..' ||
          /[<>:"|?*\x00-\x1f]/.test(part) ||
          /[. ]$/.test(part) ||
          /^(con|prn|aux|nul|com[0-9¹²³]|lpt[0-9¹²³])(?:\.|$)/i.test(part)
      )
  )
    throw new Error(`허용되지 않는 상대 경로: ${key}`)
}

export function assertUniqueKeys(keys: string[]): void {
  const seen = new Set<string>()
  for (const key of keys) {
    assertRelativeKey(key)
    const normalized = key.toLowerCase()
    if (seen.has(normalized)) throw new Error(`중복 파일 경로: ${key}`)
    seen.add(normalized)
  }
  for (const key of seen) {
    const parts = key.split('/')
    for (let i = 1; i < parts.length; i++)
      if (seen.has(parts.slice(0, i).join('/'))) throw new Error(`파일·폴더 경로 충돌: ${key}`)
  }
}
