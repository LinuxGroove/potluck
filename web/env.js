export const clock = () => BigInt(Math.floor(performance.now() * 1000));
export const __cxa_allocate_exception = () => { console.log('cxa_allocate_exception'); throw new Error('C++ exception'); };
export const __cxa_throw = () => { console.log('cxa_throw'); throw new Error('C++ throw'); };
