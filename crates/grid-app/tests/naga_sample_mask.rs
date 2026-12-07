//! DRIG patch (Fnew-amd-samplemask) check: the vendored naga declares the SPIR-V
//! `SampleMask` built-in as an array of one `u32`, as Vulkan requires
//! (VUID-SampleMask-SampleMask-04359), for the fragment input and output
//! (third_party/README.md). Upstream naga 29.0.4 declares the scalar `u32`, and
//! AMD's LLPC shader compiler crashed on DRIG's crowd card shader with it
//! (GitHub issue 103). The shader below has the crowd cards' output shape
//! (`crowd_preview.wgsl`, `GRID_SOURCE_CARD_COVERAGE`) and also reads the
//! input mask. No GPU needed.

use std::collections::HashMap;

const SHADER: &str = r"
struct CardOutput {
    @location(0) color: vec4<f32>,
    @builtin(sample_mask) samples: u32,
}

@fragment
fn fragment(@builtin(sample_mask) covered: u32, @location(0) alpha: f32) -> CardOutput {
    var out: CardOutput;
    out.color = vec4<f32>(1.0, 1.0, 1.0, alpha);
    out.samples = covered & select(0x0fu, 0x03u, alpha < 0.5);
    return out;
}
";

const OP_TYPE_INT: u32 = 21;
const OP_TYPE_ARRAY: u32 = 28;
const OP_TYPE_POINTER: u32 = 32;
const OP_CONSTANT: u32 = 43;
const OP_VARIABLE: u32 = 59;
const OP_LOAD: u32 = 61;
const OP_STORE: u32 = 62;
const OP_ACCESS_CHAIN: u32 = 65;
const OP_DECORATE: u32 = 71;
const DECORATION_BUILT_IN: u32 = 11;
const BUILT_IN_SAMPLE_MASK: u32 = 20;
const STORAGE_INPUT: u32 = 1;
const STORAGE_OUTPUT: u32 = 3;

fn spirv_words() -> Vec<u32> {
    let module = naga::front::wgsl::parse_str(SHADER).expect("WGSL parses");
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .expect("module validates");
    naga::back::spv::write_vec(&module, &info, &naga::back::spv::Options::default(), None)
        .expect("SPIR-V writes")
}

#[test]
fn sample_mask_built_ins_are_one_element_u32_arrays() {
    let words = spirv_words();
    // Instructions after the five-word header: (opcode, operands).
    let mut instructions = Vec::new();
    let mut at = 5;
    while at < words.len() {
        let count = (words[at] >> 16) as usize;
        assert!(count > 0 && at + count <= words.len(), "malformed SPIR-V");
        instructions.push((words[at] & 0xffff, &words[at + 1..at + count]));
        at += count;
    }
    let mut ints = HashMap::new(); // id -> (width, signed)
    let mut arrays = HashMap::new(); // id -> (element type, length id)
    let mut pointers = HashMap::new(); // id -> (storage class, pointee)
    let mut constants = HashMap::new(); // id -> value
    let mut variables = HashMap::new(); // id -> pointer type
    let mut sample_masks = Vec::new();
    for &(op, o) in &instructions {
        match op {
            OP_TYPE_INT => {
                ints.insert(o[0], (o[1], o[2]));
            }
            OP_TYPE_ARRAY => {
                arrays.insert(o[0], (o[1], o[2]));
            }
            OP_TYPE_POINTER => {
                pointers.insert(o[0], (o[1], o[2]));
            }
            OP_CONSTANT => {
                constants.insert(o[1], o[2]);
            }
            OP_VARIABLE => {
                variables.insert(o[1], o[0]);
            }
            OP_DECORATE if o[1] == DECORATION_BUILT_IN && o[2] == BUILT_IN_SAMPLE_MASK => {
                sample_masks.push(o[0]);
            }
            _ => {}
        }
    }

    let mut classes = Vec::new();
    for &var in &sample_masks {
        let &(class, pointee) = &pointers[&variables[&var]];
        let Some(&(element, length)) = arrays.get(&pointee) else {
            panic!("SampleMask variable {var} is not an array (VUID-SampleMask-SampleMask-04359)");
        };
        assert_eq!(
            ints.get(&element),
            Some(&(32, 0)),
            "SampleMask element is u32"
        );
        assert_eq!(
            constants.get(&length),
            Some(&1),
            "SampleMask array has one element"
        );
        classes.push(class);

        // Every use of the variable goes through element 0; none loads or
        // stores the whole array.
        for &(op, o) in &instructions {
            match op {
                OP_LOAD => assert_ne!(o[2], var, "whole-array load of SampleMask"),
                OP_STORE => assert_ne!(o[0], var, "whole-array store of SampleMask"),
                OP_ACCESS_CHAIN if o[2] == var => {
                    assert_eq!(o.len(), 4, "one index into SampleMask");
                    assert_eq!(constants.get(&o[3]), Some(&0), "SampleMask index is 0");
                    assert_eq!(
                        pointers[&o[0]],
                        (class, element),
                        "pointer to the u32 element"
                    );
                }
                _ => {}
            }
        }
        let chained = instructions
            .iter()
            .any(|&(op, o)| op == OP_ACCESS_CHAIN && o[2] == var);
        assert!(
            chained,
            "SampleMask variable {var} is used through element 0"
        );
    }
    classes.sort_unstable();
    assert_eq!(
        classes,
        [STORAGE_INPUT, STORAGE_OUTPUT],
        "input and output SampleMask"
    );
}
