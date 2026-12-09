(() => {
  "use strict";
  const decoder = new TextDecoder("ascii");

  function inspect(buffer) {
    const file = new DataView(buffer);
    function requireRange(offset, size, length = file.byteLength) {
      if (!Number.isSafeInteger(offset) || offset < 0 || size < 0 || offset + size > length) {
        throw new Error("A PE record extends outside its declared bounds.");
      }
    }
    requireRange(0, 64);
    if (file.getUint16(0, true) !== 0x5a4d) throw new Error("The file has no MZ executable header.");
    const pe = file.getUint32(60, true);
    requireRange(pe, 24);
    if (file.getUint32(pe, true) !== 0x4550) throw new Error("The file has no PE signature.");
    const machine = file.getUint16(pe + 4, true);
    const count = file.getUint16(pe + 6, true);
    const optionalSize = file.getUint16(pe + 20, true);
    const optional = pe + 24;
    requireRange(optional, optionalSize);
    if (machine !== 0x8664 || optionalSize < 112 || file.getUint16(optional, true) !== 0x20b) {
      throw new Error("This loader currently supports AMD64 PE32+ images.");
    }
    if (!count || count > 96) throw new Error("The section count is invalid.");
    requireRange(optional + optionalSize, count * 40);
    const imageSize = file.getUint32(optional + 56, true);
    const headerSize = file.getUint32(optional + 60, true);
    const entry = file.getUint32(optional + 16, true);
    const imageBase = file.getBigUint64(optional + 24, true);
    const subsystem = file.getUint16(optional + 68, true);
    const isLibrary = Boolean(file.getUint16(pe + 22, true) & 0x2000);
    const directoryCount = file.getUint32(optional + 108, true);
    if (directoryCount > Math.floor((optionalSize - 112) / 8)) throw new Error("The directory table is truncated.");
    if (!imageSize || imageSize > 512 * 1024 * 1024) throw new Error("The image exceeds the 512 MiB loader limit.");
    requireRange(0, headerSize);
    requireRange(0, headerSize, imageSize);
    if (headerSize < optional + optionalSize + count * 40) throw new Error("The section table lies outside the headers.");
    const mapped = new Uint8Array(imageSize);
    mapped.set(new Uint8Array(buffer, 0, headerSize));
    const sections = [];
    for (let i = 0; i < count; i++) {
      const start = optional + optionalSize + i * 40;
      const name = decoder.decode(new Uint8Array(buffer, start, 8)).split("\0")[0];
      const virtualSize = file.getUint32(start + 8, true);
      const address = file.getUint32(start + 12, true);
      const rawSize = file.getUint32(start + 16, true);
      const rawStart = file.getUint32(start + 20, true);
      const flags = file.getUint32(start + 36, true);
      const size = Math.max(virtualSize, rawSize);
      if (size) {
        requireRange(address, size, imageSize);
        if (address < headerSize || sections.some(s => s.size && address < s.address + s.size && s.address < address + size)) {
          throw new Error("The image contains overlapping virtual sections.");
        }
      }
      if (rawSize) {
        requireRange(rawStart, rawSize);
        mapped.set(new Uint8Array(buffer, rawStart, rawSize), address);
      }
      sections.push({ name, address, size, rawSize, flags });
    }
    if (entry && !sections.some(s => (s.flags & 0x20000000) && entry >= s.address && entry < s.address + s.size)) {
      throw new Error("The entry point lies outside executable sections.");
    }

    function fileBackedEnd(rva, size) {
      if (rva < headerSize && rva + size <= headerSize) return headerSize;
      const section = sections.find(s => rva >= s.address && rva + size <= s.address + s.rawSize);
      if (!section) throw new Error("An import record points outside file-backed image data.");
      return section.address + section.rawSize;
    }
    const image = new DataView(mapped.buffer);
    const imports = [];
    const importRva = directoryCount > 1 ? file.getUint32(optional + 120, true) : 0;
    const importSize = directoryCount > 1 ? file.getUint32(optional + 124, true) : 0;
    if (importRva) {
      fileBackedEnd(importRva, importSize);
      let terminated = false;
      for (let row = importRva; row + 20 <= importRva + importSize; row += 20) {
        const fields = Array.from({length: 5}, (_, i) => image.getUint32(row + i * 4, true));
        if (fields.every(n => n === 0)) { terminated = true; break; }
        const rva = fields[3];
        if (!rva) throw new Error("An import descriptor has no library name.");
        const end = Math.min(fileBackedEnd(rva, 1), rva + 512);
        const stop = mapped.indexOf(0, rva);
        if (stop <= rva || stop >= end) throw new Error("An import library name is unterminated.");
        imports.push(decoder.decode(mapped.subarray(rva, stop)));
      }
      if (!terminated) throw new Error("The import descriptor table is unterminated.");
    }
    const xboxImports = ["d3d12_xs.dll", "xg_xs.dll", "xboxbvhbuilder.dll"];
    const xboxTarget = subsystem === 14 || imports.some(name => xboxImports.includes(name.toLowerCase()));
    const launchTarget = xboxTarget ? "xbox" : !isLibrary && [2, 3].includes(subsystem) ? "windows" : "unsupported";
    return {
      machine: "AMD64", format: "PE32+", fileSize: file.byteLength,
      imageSize, entry, imageBase: "0x" + imageBase.toString(16).toUpperCase(),
      sections, imports, launchTarget
    };
  }

  if (typeof module !== "undefined") module.exports = { inspect };
  else globalThis.ForgeLoader = Object.freeze({ inspect });
})();
