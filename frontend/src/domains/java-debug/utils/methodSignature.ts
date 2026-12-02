/**
 * Java 方法签名 / method_id 解析工具：
 * 支持：
 * 1) method_id：`com.example.OrderService#createOrder(CreateOrderRequest,long)`
 * 2) Java 声明：`public static OrderResult createOrder(CreateOrderRequest req, long userId)`
 * 3) 简写声明：`quote(String sku, List<Long> ids)`
 */
import type { JavaParamInfo } from '@/types/miyoApi.d'

const PRIMITIVES = new Set([
  'boolean',
  'byte',
  'short',
  'int',
  'long',
  'float',
  'double',
  'char',
])

const MODIFIERS = new Set([
  'public',
  'protected',
  'private',
  'static',
  'final',
  'synchronized',
  'abstract',
  'native',
  'default',
  'strictfp',
])

export interface ParsedJavaSignature {
  className: string
  methodName: string
  returnType: string
  returnGeneric: string
  staticMethod: boolean
  params: JavaParamInfo[]
  paramTypes: string[]
  methodId: string
  signature: string
}

/** 按顶层逗号切分参数列表（忽略 `<...>` 和 `(...)` 内部逗号）。 */
export function splitTopLevelComma(input: string): string[] {
  const out: string[] = []
  let angleDepth = 0
  let parenDepth = 0
  let start = 0
  for (let i = 0; i < input.length; i += 1) {
    const ch = input[i]
    if (ch === '<') angleDepth += 1
    else if (ch === '>' && angleDepth > 0) angleDepth -= 1
    else if (ch === '(') parenDepth += 1
    else if (ch === ')' && parenDepth > 0) parenDepth -= 1
    else if (ch === ',' && angleDepth === 0 && parenDepth === 0) {
      const part = input.slice(start, i).trim()
      if (part) out.push(part)
      start = i + 1
    }
  }
  const tail = input.slice(start).trim()
  if (tail) out.push(tail)
  return out
}

/** 剥离泛型与注解后取擦除类型名（`List<Long>` -> `List`，`String...` -> `String[]`）。 */
export function eraseJavaType(rawType: string): { typeName: string; genericType: string } {
  let cleaned = rawType.trim().replace(/\s+/g, ' ')
  if (cleaned.endsWith('...')) {
    cleaned = `${cleaned.slice(0, -3).trim()}[]`
  }
  const lt = cleaned.indexOf('<')
  if (lt === -1) {
    return { typeName: cleaned, genericType: '' }
  }
  // 保留泛型后可能跟的数组下标，如 List<String>[]
  const gt = cleaned.lastIndexOf('>')
  const suffix = gt > lt ? cleaned.slice(gt + 1).trim() : ''
  return {
    typeName: `${cleaned.slice(0, lt).trim()}${suffix}`,
    genericType: cleaned,
  }
}

/** 去除参数前导注解（如 `@RequestParam("x") String id`）与 `final`。 */
function stripParamPrefixes(token: string): string {
  let rest = token.trim()
  while (rest.startsWith('@')) {
    let i = 1
    while (i < rest.length && /[\w.$]/.test(rest[i]!)) i += 1
    if (rest[i] === '(') {
      let depth = 1
      i += 1
      while (i < rest.length && depth > 0) {
        if (rest[i] === '(') depth += 1
        else if (rest[i] === ')') depth -= 1
        i += 1
      }
    }
    rest = rest.slice(i).trim()
  }
  return rest.replace(/^final\s+/, '').trim()
}

/** 找到不在 `<...>` 内的最后一个空白位置，用来切分「类型」和「参数名」。 */
function lastTopLevelSpace(text: string): number {
  let angleDepth = 0
  let idx = -1
  for (let i = 0; i < text.length; i += 1) {
    const ch = text[i]
    if (ch === '<') angleDepth += 1
    else if (ch === '>' && angleDepth > 0) angleDepth -= 1
    else if (/\s/.test(ch!) && angleDepth === 0) idx = i
  }
  return idx
}

function parseParamList(rawParams: string): JavaParamInfo[] {
  const trimmed = rawParams.trim()
  if (!trimmed) return []
  return splitTopLevelComma(trimmed).map((item, idx) => {
    const cleaned = stripParamPrefixes(item)
    const spaceIdx = lastTopLevelSpace(cleaned)
    let rawType: string
    let name: string
    if (spaceIdx > 0) {
      rawType = cleaned.slice(0, spaceIdx).trim()
      name = cleaned.slice(spaceIdx + 1).trim()
      // 支持 `String args[]` 风格数组后缀
      if (name.endsWith('[]')) {
        name = name.slice(0, -2).trim()
        rawType = `${rawType}[]`
      }
    } else {
      rawType = cleaned
      name = `arg${idx}`
    }
    const { typeName, genericType } = eraseJavaType(rawType)
    return {
      name: name || `arg${idx}`,
      type_name: typeName,
      generic_type: genericType,
      required: PRIMITIVES.has(typeName),
    }
  })
}

/** 切分声明头部（修饰符 + 返回类型 + 方法名），支持泛型返回类型如 `Map<String, Object> foo`。 */
function tokenizeDeclHeader(header: string): string[] {
  const tokens: string[] = []
  let angleDepth = 0
  let current = ''
  for (let i = 0; i < header.length; i += 1) {
    const ch = header[i]!
    if (ch === '<') {
      angleDepth += 1
      current += ch
    } else if (ch === '>' && angleDepth > 0) {
      angleDepth -= 1
      current += ch
    } else if (/\s/.test(ch) && angleDepth === 0) {
      if (current) {
        tokens.push(current)
        current = ''
      }
    } else {
      current += ch
    }
  }
  if (current) tokens.push(current)
  return tokens
}

export function parseJavaSignature(
  rawInput: string,
  fallbackClassName = '',
): ParsedJavaSignature | null {
  const cleaned = rawInput
    .trim()
    .replace(/;+\s*$/, '')
    .replace(/\{[\s\S]*$/, '')
    .replace(/\sthrows\s+[\w.,\s]+$/, '')
    .trim()
  if (!cleaned) return null

  const openIdx = cleaned.indexOf('(')
  const closeIdx = cleaned.lastIndexOf(')')
  if (openIdx === -1 || closeIdx < openIdx) return null

  const headerPart = cleaned.slice(0, openIdx).trim()
  const paramsPart = cleaned.slice(openIdx + 1, closeIdx).trim()
  if (!headerPart) return null

  // 形态 A：Class#method(...)
  const hashIdx = headerPart.indexOf('#')
  if (hashIdx > 0) {
    const cls = headerPart.slice(0, hashIdx).trim()
    const methodName = headerPart.slice(hashIdx + 1).trim()
    if (!cls || !methodName) return null
    const params = parseParamList(paramsPart)
    const paramTypes = params.map((p) => p.type_name)
    const methodId = `${cls}#${methodName}(${paramTypes.join(',')})`
    return {
      className: cls,
      methodName,
      returnType: 'Object',
      returnGeneric: '',
      staticMethod: false,
      params,
      paramTypes,
      methodId,
      signature: `${methodName}(${params.map((p) => p.generic_type || p.type_name).join(', ')})`,
    }
  }

  // 形态 B：[modifiers] [ReturnType] methodName(...)
  // 先去掉前置注解（如 @Override）
  const headerNoAnno = headerPart.replace(/^(@[\w.$]+(\([^)]*\))?\s*)+/, '').trim()
  const tokens = tokenizeDeclHeader(headerNoAnno)
  if (tokens.length === 0) return null

  let staticMethod = false
  const nonMod: string[] = []
  for (const tok of tokens) {
    if (MODIFIERS.has(tok)) {
      if (tok === 'static') staticMethod = true
    } else if (!tok.startsWith('<')) {
      // 跳过方法级泛型参数 `<T>`
      nonMod.push(tok)
    }
  }
  if (nonMod.length === 0) return null

  const methodName = nonMod[nonMod.length - 1]!
  const rawRet = nonMod.length >= 2 ? nonMod.slice(0, -1).join(' ') : 'void'
  const { typeName: returnType, genericType: returnGeneric } = eraseJavaType(rawRet)

  const params = parseParamList(paramsPart)
  const paramTypes = params.map((p) => p.type_name)
  const className = fallbackClassName.trim()
  const methodId = className
    ? `${className}#${methodName}(${paramTypes.join(',')})`
    : `${methodName}(${paramTypes.join(',')})`
  const retDisplay = returnGeneric || returnType || 'void'
  const sigParams = params.map((p) => `${p.generic_type || p.type_name} ${p.name}`).join(', ')
  const signature = `${staticMethod ? 'static ' : ''}${retDisplay} ${methodName}(${sigParams})`

  return {
    className,
    methodName,
    returnType: returnType || 'void',
    returnGeneric,
    staticMethod,
    params,
    paramTypes,
    methodId,
    signature,
  }
}
