use std::fs;
use std::io;

const BASE_VADDR: u64 = 0x40_0000;
const ELF_HEADER_SIZE: usize = 64;
const PROG_HEADER_SIZE: usize = 56;
const ENTRY_OFFSET: usize = ELF_HEADER_SIZE + PROG_HEADER_SIZE; // 0x78

fn push_elf_header(out: &mut Vec<u8>, entry: u64, file_size: u64) {
    // e_ident: magic, 64-bit, little-endian, ELF v1, SysV ABI
    out.extend_from_slice(&[
        0x7F, b'E', b'L', b'F', 2, 1, 1, 0,
        0, 0, 0, 0, 0, 0, 0, 0,
    ]);
    out.extend_from_slice(&2u16.to_le_bytes()); // e_type: ET_EXEC
    out.extend_from_slice(&0x3Eu16.to_le_bytes()); // e_machine: EM_X86_64
    out.extend_from_slice(&1u32.to_le_bytes()); // e_version
    out.extend_from_slice(&entry.to_le_bytes()); // e_entry
    out.extend_from_slice(&(ELF_HEADER_SIZE as u64).to_le_bytes()); // e_phoff
    out.extend_from_slice(&0u64.to_le_bytes()); // e_shoff
    out.extend_from_slice(&0u32.to_le_bytes()); // e_flags
    out.extend_from_slice(&(ELF_HEADER_SIZE as u16).to_le_bytes()); // e_ehsize
    out.extend_from_slice(&(PROG_HEADER_SIZE as u16).to_le_bytes()); // e_phentsize
    out.extend_from_slice(&1u16.to_le_bytes()); // e_phnum
    out.extend_from_slice(&0u16.to_le_bytes()); // e_shentsize
    out.extend_from_slice(&0u16.to_le_bytes()); // e_shnum
    out.extend_from_slice(&0u16.to_le_bytes()); // e_shstrndx

    // Single PT_LOAD segment (R + X) covering the whole file
    out.extend_from_slice(&1u32.to_le_bytes()); // p_type: PT_LOAD
    out.extend_from_slice(&5u32.to_le_bytes()); // p_flags: PF_R | PF_X
    out.extend_from_slice(&0u64.to_le_bytes()); // p_offset
    out.extend_from_slice(&BASE_VADDR.to_le_bytes()); // p_vaddr
    out.extend_from_slice(&BASE_VADDR.to_le_bytes()); // p_paddr
    out.extend_from_slice(&file_size.to_le_bytes()); // p_filesz
    out.extend_from_slice(&file_size.to_le_bytes()); // p_memsz
    out.extend_from_slice(&0x1000u64.to_le_bytes()); // p_align
}
/// Emits a standalone x86_64 Linux ELF64 executable that prints each line
/// using raw `sys_write` and exits with status 0 via `sys_exit`.
pub fn emit_print_binary(lines: &[String], out_path: &str) -> io::Result<()> {
    let mut code = Vec::new();
    let mut patches: Vec<(usize, usize, usize)> = Vec::new(); // (patch_pos, data_off, len)
    let mut data = Vec::new();

    for line in lines {
        let off = data.len();
        data.extend_from_slice(line.as_bytes());
        data.push(b'\n');
        let len = data.len() - off;

        // mov eax, 1 (SYS_write)
        code.extend_from_slice(&[0xB8, 0x01, 0x00, 0x00, 0x00]);
        // mov edi, 1 (stdout)
        code.extend_from_slice(&[0xBF, 0x01, 0x00, 0x00, 0x00]);
        // movabs rsi, <string_vaddr>
        code.extend_from_slice(&[0x48, 0xBE]);
        let patch_pos = code.len();
        code.extend_from_slice(&0u64.to_le_bytes());
        // mov edx, <len>
        code.push(0xBA);
        code.extend_from_slice(&(len as u32).to_le_bytes());
        // syscall
        code.extend_from_slice(&[0x0F, 0x05]);

        patches.push((patch_pos, off, len));
    }

    // mov eax, 60 (SYS_exit)
    code.extend_from_slice(&[0xB8, 0x3C, 0x00, 0x00, 0x00]);
    // xor edi, edi (exit code 0)
    code.extend_from_slice(&[0x31, 0xFF]);
    // syscall
    code.extend_from_slice(&[0x0F, 0x05]);

    // Patch string virtual addresses now that code.len() is final
    let data_vaddr = BASE_VADDR + (ENTRY_OFFSET + code.len()) as u64;
    for (patch_pos, off, _len) in patches {
        let addr = data_vaddr + off as u64;
        code[patch_pos..patch_pos + 8].copy_from_slice(&addr.to_le_bytes());
    }

    let total_size = (ENTRY_OFFSET + code.len() + data.len()) as u64;
    let mut file_bytes = Vec::with_capacity(total_size as usize);
    push_elf_header(&mut file_bytes, BASE_VADDR + ENTRY_OFFSET as u64, total_size);
    file_bytes.extend_from_slice(&code);
    file_bytes.extend_from_slice(&data);

    fs::write(out_path, &file_bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(out_path)?.permissions();
        perms.set_mode(0o755);
        fs::set_permissions(out_path, perms)?;
    }
    Ok(())
}
