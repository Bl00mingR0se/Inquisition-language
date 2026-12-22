use std::fs;
use std::io;

const BASE_VADDR: u64 = 0x40_0000;
const ELF_HEADER_SIZE: usize = 64;
const PROG_HEADER_SIZE: usize = 56;
const ENTRY_OFFSET: usize = ELF_HEADER_SIZE + PROG_HEADER_SIZE; // 0x78 (4-byte aligned)

#[inline]
fn movz(rd: u32, imm16: u16, hw: u32) -> u32 {
    0xD280_0000 | (hw << 21) | ((imm16 as u32) << 5) | (rd & 0x1F)
}

#[inline]
fn movk(rd: u32, imm16: u16, hw: u32) -> u32 {
    0xF280_0000 | (hw << 21) | ((imm16 as u32) << 5) | (rd & 0x1F)
}

fn push_u64_imm(code: &mut Vec<u32>, rd: u32, val: u64) {
    code.push(movz(rd, (val & 0xFFFF) as u16, 0));
    code.push(movk(rd, ((val >> 16) & 0xFFFF) as u16, 1));
    code.push(movk(rd, ((val >> 32) & 0xFFFF) as u16, 2));
    code.push(movk(rd, ((val >> 48) & 0xFFFF) as u16, 3));
}

fn push_elf_header(out: &mut Vec<u8>, entry: u64, file_size: u64) {
    out.extend_from_slice(&[
        0x7F, b'E', b'L', b'F', 2, 1, 1, 0,
        0, 0, 0, 0, 0, 0, 0, 0,
    ]);
    out.extend_from_slice(&2u16.to_le_bytes()); // e_type: ET_EXEC
    out.extend_from_slice(&0xB7u16.to_le_bytes()); // e_machine: EM_AARCH64 (183)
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
/// Emits a standalone AArch64 (ARM64) Linux/Android ELF64 executable
/// that prints each line using raw `svc #0` (`SYS_write = 64`) and exits 0 (`SYS_exit = 93`).
pub fn emit_print_binary(lines: &[String], out_path: &str) -> io::Result<()> {
    let mut insns: Vec<u32> = Vec::new();
    let mut patches: Vec<(usize, usize)> = Vec::new(); // (insn_index, data_off)
    let mut data: Vec<u8> = Vec::new();

    for line in lines {
        let off = data.len();
        data.extend_from_slice(line.as_bytes());
        data.push(b'\n');
        let len = data.len() - off;

        // mov x8, #64 (SYS_write)
        insns.push(movz(8, 64, 0));
        // mov x0, #1 (stdout)
        insns.push(movz(0, 1, 0));
        // movz/movk x1, <string_vaddr>
        let patch_idx = insns.len();
        push_u64_imm(&mut insns, 1, 0);
        // mov x2, <len>
        push_u64_imm(&mut insns, 2, len as u64);
        // svc #0
        insns.push(0xD400_0001);

        patches.push((patch_idx, off));
    }

    // mov x8, #93 (SYS_exit)
    insns.push(movz(8, 93, 0));
    // mov x0, #0 (exit code 0)
    insns.push(movz(0, 0, 0));
    // svc #0
    insns.push(0xD400_0001);

    // Patch string virtual addresses now that code byte length is final
    let code_bytes_len = insns.len() * 4;
    let data_vaddr = BASE_VADDR + (ENTRY_OFFSET + code_bytes_len) as u64;
    for (patch_idx, off) in patches {
        let addr = data_vaddr + off as u64;
        insns[patch_idx] = movz(1, (addr & 0xFFFF) as u16, 0);
        insns[patch_idx + 1] = movk(1, ((addr >> 16) & 0xFFFF) as u16, 1);
        insns[patch_idx + 2] = movk(1, ((addr >> 32) & 0xFFFF) as u16, 2);
        insns[patch_idx + 3] = movk(1, ((addr >> 48) & 0xFFFF) as u16, 3);
    }

    let total_size = (ENTRY_OFFSET + code_bytes_len + data.len()) as u64;
    let mut file_bytes = Vec::with_capacity(total_size as usize);
    push_elf_header(&mut file_bytes, BASE_VADDR + ENTRY_OFFSET as u64, total_size);
    for insn in insns {
        file_bytes.extend_from_slice(&insn.to_le_bytes());
    }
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
