import { minimatch } from 'minimatch'

import type { FilterRule } from '../shared/schema'
export type { FilterRule } from '../shared/schema'

/**
 * Evaluates whether a file should be included in the backup based on composite rules.
 * Default behavior: If include rules exist, file must match at least one include rule.
 * If file matches any exclude rule, it is excluded.
 */
export function evaluateFilters(
  relativePath: string,
  size: number,
  mtimeMs: number,
  legacyExcludes: string[] = [],
  advancedRules: FilterRule[] = []
): boolean {
  // Normalize Windows paths to posix relative
  const normalizedPath = relativePath.replace(/\\/g, '/')

  // 1. Legacy glob excludes
  for (const pat of legacyExcludes) {
    if (
      minimatch(normalizedPath, pat, {
        dot: true,
        nocase: process.platform === 'win32',
        matchBase: true
      })
    ) {
      return false // Excluded
    }
  }

  if (advancedRules.length === 0) {
    return true
  }

  const includeRules = advancedRules.filter((r) => r.type === 'include')
  const excludeRules = advancedRules.filter((r) => r.type === 'exclude')

  // 2. Evaluate Include Rules (if any include rule is defined, file must match at least one)
  if (includeRules.length > 0) {
    let matchedInclude = false
    for (const rule of includeRules) {
      if (matchesRule(normalizedPath, size, mtimeMs, rule)) {
        matchedInclude = true
        break
      }
    }
    if (!matchedInclude) return false
  }

  // 3. Evaluate Exclude Rules (if any match, exclude)
  for (const rule of excludeRules) {
    if (matchesRule(normalizedPath, size, mtimeMs, rule)) {
      return false
    }
  }

  return true
}

function matchesRule(
  relativePath: string,
  size: number,
  mtimeMs: number,
  rule: FilterRule
): boolean {
  switch (rule.kind) {
    case 'glob': {
      if (!rule.pattern) return false
      return minimatch(relativePath, rule.pattern, {
        dot: true,
        nocase: process.platform === 'win32',
        matchBase: true
      })
    }
    case 'regex': {
      if (!rule.pattern) return false
      try {
        const regex = new RegExp(rule.pattern, process.platform === 'win32' ? 'i' : undefined)
        return regex.test(relativePath)
      } catch {
        return false
      }
    }
    case 'size': {
      return (
        (rule.minSize === undefined || size >= rule.minSize) &&
        (rule.maxSize === undefined || size <= rule.maxSize)
      )
    }
    case 'date': {
      const fileDate = new Date(mtimeMs).getTime()
      return (
        (!rule.minDate || fileDate >= new Date(rule.minDate).getTime()) &&
        (!rule.maxDate || fileDate <= new Date(rule.maxDate).getTime())
      )
    }
    default:
      return false
  }
}
