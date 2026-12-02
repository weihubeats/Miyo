import { describe, expect, it } from 'vitest'
import { parseJavaSignature } from './methodSignature'

describe('parseJavaSignature', () => {
  it('parses full Java method declaration with generics and annotations', () => {
    const parsed = parseJavaSignature(
      'public OrderResult createOrder(@RequestBody CreateOrderRequest req, long userId, List<Long> itemIds)',
      'com.example.OrderService',
    )
    expect(parsed).not.toBeNull()
    expect(parsed!.className).toBe('com.example.OrderService')
    expect(parsed!.methodName).toBe('createOrder')
    expect(parsed!.returnType).toBe('OrderResult')
    expect(parsed!.staticMethod).toBe(false)
    expect(parsed!.paramTypes).toEqual(['CreateOrderRequest', 'long', 'List'])
    expect(parsed!.methodId).toBe(
      'com.example.OrderService#createOrder(CreateOrderRequest,long,List)',
    )
    expect(parsed!.params).toEqual([
      { name: 'req', type_name: 'CreateOrderRequest', generic_type: '', required: false },
      { name: 'userId', type_name: 'long', generic_type: '', required: true },
      { name: 'itemIds', type_name: 'List', generic_type: 'List<Long>', required: false },
    ])
  })

  it('handles static methods and Map<K, V> without splitting inner commas', () => {
    const parsed = parseJavaSignature(
      'public static Map<String, Object> merge(Map<String, Object> base, int limit);',
      'com.example.Util',
    )
    expect(parsed).not.toBeNull()
    expect(parsed!.staticMethod).toBe(true)
    expect(parsed!.returnType).toBe('Map')
    expect(parsed!.returnGeneric).toBe('Map<String, Object>')
    expect(parsed!.paramTypes).toEqual(['Map', 'int'])
    expect(parsed!.params[0]).toEqual({
      name: 'base',
      type_name: 'Map',
      generic_type: 'Map<String, Object>',
      required: false,
    })
  })

  it('parses method_id form directly', () => {
    const parsed = parseJavaSignature('com.example.Calculator#add(long,long)')
    expect(parsed).not.toBeNull()
    expect(parsed!.className).toBe('com.example.Calculator')
    expect(parsed!.methodName).toBe('add')
    expect(parsed!.paramTypes).toEqual(['long', 'long'])
    expect(parsed!.params[0]!.required).toBe(true)
    expect(parsed!.params[0]!.name).toBe('arg0')
  })
})
