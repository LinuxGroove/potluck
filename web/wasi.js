export const clock_time_get = (id, precision, out) => {
  const v = new DataView(window.__mem.buffer);
  v.setBigUint64(out, BigInt(Math.floor(performance.timeOrigin * 1e6 + performance.now() * 1e6)), true);
  return 0;
};
export const fd_close = () => 0;
export const fd_fdstat_get = () => 8;
export const fd_seek = () => 70;
export const fd_write = () => { console.log('fd_write'); return 8; };
