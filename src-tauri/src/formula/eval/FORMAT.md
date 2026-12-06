# Formula Format Guide

## Overview

This library evaluates formulas with buffer data substitution. Formulas follow a specific format that starts with a type indicator followed by an expression.

## Formula Structure

### Recommended Format

Formulas should be structured as:
- **Integer formulas**: `i(<expression>)`
- **Float formulas**: `f(<expression>)`

**Examples:**
```
i(b{0}+5)              # Add 5 to buffer byte 0 (integer)
f((b{0}+b{1})/2.0)     # Average of two buffer bytes (float)
i((b{0}&$0C)/$04)      # Bitwise AND then divide (integer)
f(b{0}*191.25/255)     # Scale buffer value (float)
```

### Legacy Format (Auto-converted)

For backward compatibility, the library also accepts formulas without explicit parentheses:
```
ib{0}+5                # Auto-wrapped to i(b{0}+5)
fb{0}*1.5              # Auto-wrapped to f(b{0}*1.5)
```

The implementation automatically wraps these in parentheses internally.

### Type Indicators

The type indicator is case-insensitive (`i` or `I`, `f` or `F`), though lowercase is standard in applications.

- **`i`** - Integer formula
  - Supports: arithmetic (+, -, *, /), bitwise (&, |, ^, ~, <<, >>), buffer substitution, hex values, power operations
  - Returns: Integer result as string

- **`f`** - Float formula
  - Supports: arithmetic (+, -, *, /), buffer substitution, hex values, power operations, and bitwise `&`, `|`, `^`, `<<`, `>>` on whole-number operands (e.g. masking a byte before float math: `f((b{0}&$0F)/3)`)
  - Does NOT support: `~`
  - Returns: Float result as string (formatted with specified decimal places)

## Expression Components

### Buffer Substitution

**Single byte:**
- `b{offset}` - Read unsigned byte at offset
- `s{offset}` - Read signed byte at offset

**Multi-byte (big-endian):**
- `b{off1,off2,...}` - Read the listed offsets as one unsigned big-endian value (the offsets need not be consecutive or ascending, e.g. `b{3,2,1,0}`)
- `s{off1,off2,...}` - Same, sign-extended from the first listed byte

Each offset may be an integer expression over digits and `+ - * /`, e.g. `b{0 + 4}` or `b{0 + 0,0 + 1}`.

**Examples:**
```
i(b{0})           # Read byte at offset 0
i(b{0,1})         # Bytes 0 and 1 as a 16-bit big-endian value
i(s{1})           # Read signed byte at offset 1
f(b{0}+b{1})      # Sum of bytes at offsets 0 and 1
```

### Hex Values

Prefix with `$` to specify hexadecimal values:
```
i($FF)            # 255 in decimal
i(b{0}&$0C)       # Bitwise AND with 0x0C
i($10+$20)        # 16 + 32 = 48
```

### Power Operations

Format: `p{base,exponent}`
```
i(p{2,3})         # 2^3 = 8
f(p{b{0},2.0})    # Square of buffer byte 0
i(p{10,b{1}})     # 10 raised to the value in buffer byte 1
```

### Arithmetic Operations

**Supported by both Integer and Float:**
- `+` Addition
- `-` Subtraction
- `*` Multiplication
- `/` Division

**Operator precedence:**
1. Parentheses (highest)
2. Multiplication and division
3. Addition and subtraction (lowest)

**Examples:**
```
i(b{0}+5)              # Addition
i((b{0}*2)+3)          # Multiplication before addition
f((b{0}+b{1})/2.0)     # Average (division)
```

### Bitwise Operations

- `~` Bitwise NOT
- `&` Bitwise AND
- `|` Bitwise OR
- `^` Bitwise XOR
- `<<` Left shift
- `>>` Right shift

All of these work in integer formulas; float formulas support everything except `~`.

**Examples:**
```
i(~b{0})              # Bitwise NOT
i((b{0}&$F0)>>4)      # Mask and shift
i(b{0}|b{1})          # Bitwise OR
i(b{0}^$FF)           # Bitwise XOR
```

## Numeric Behavior

Results match the original DLL, which is built on the Visual C++ 2010 C runtime, including its quirks. These
are verified against the DLL itself (see `tools/formula-oracle/README.md`).

- **Integer arithmetic** is signed 32-bit with wraparound; operands are read with `atoi`, which saturates at
  the `i32` limits. Results print as signed (`%d`), so `255*16777216` gives `-16777216`.
- **Bitwise `& | ^`** read their operands with `strtoul` and print the result signed. Operands are digits only,
  so `b{0}&FF` (no `$`) is `b{0} & 0` with `FF` left behind.
- **Shifts** use the low 5 bits of the count (x86), and `>>` is arithmetic.
- **Multi-byte reads** add `byte << shift` in 32 bits, with the shift also masked to 5 bits, so a read of more
  than 4 bytes wraps around (`b{0,1,2,3,4}` is not a 40-bit value). `b{}` prints unsigned, `s{}` signed.
- **Float arithmetic** rounds every intermediate result to 6 decimals (the DLL formats each with `%f`), and the
  final value is formatted with the requested decimals. Both use the old C runtime's `printf`, which converts to
  17 significant digits and then rounds half away from zero: `44.5` at 0 decimals is `45`, `1.5605` at 3 is
  `1.561`.
- **Conditions** compare with `atoi`/`strtol` (integer type) or `atof` (float type), each reading only the
  numeric prefix of its side. `$00 $01` on the right is `$00`, because spaces are removed and `strtol` stops at
  the second `$`.

Constructs the DLL rejects but this evaluator accepts (the data relies on them): bitwise operators and `$hex`
in float formulas, `&&` and a single `&` between comparisons, a buffer expression on the right of `?op`, and the
plain `?>` / `?<` operators (the DLL only accepts `?>=`, `?>>`, `?<=`, `?<<`).

## Conditional Expressions

For `eval_check()`, conditions use the format: `<expression>?<operator><value>`

### Comparison Operators

- `?==` Equal
- `?!=` Not equal
- `?>` Greater than
- `?<` Less than
- `?>=` Greater than or equal
- `?<=` Less than or equal
- `?<<` / `?>>` Strictly less / greater (same result as `?<` / `?>`)

The value after the operator is normally a number or `$hex` value, but may also be a buffer expression: `b{0,1}?<=b{2,3}`.

### Combining Conditions

Whole comparisons can be joined with `&&`, and every part must hold. A single `&` between parenthesized comparisons behaves the same way, since the data uses both:

```
((b{9})?>=$00) && ((b{9})?<=$28)
(b{0}&$01 ?== $01) & (b{1}&$02 ?== $02)
```

A single `&` anywhere else is the bitwise operator.

**Examples:**
```rust
eval_check("i", "b{0}?==5", &buffer)          // Check if b{0} equals 5
eval_check("i", "(b{0}+b{1})?>10", &buffer)   // Check if sum > 10
eval_check("i", "b{0}&$01?==$01", &buffer)    // Check if bit 0 is set
eval_check("f", "(b{0}/2.0)?<5.0", &buffer)   // Float comparison
```

## Complete Examples

### Integer Formulas

```rust
use eval::eval_value;

let buffer = vec![0x0C, 0x05, 0x10];

// Simple value
eval_value("i(b{0})", &buffer, 0);           // "12"

// Arithmetic
eval_value("i(b{0}+b{1})", &buffer, 0);      // "17" (12 + 5)

// Bitwise operations
eval_value("i((b{0}&$0C)/$04)", &buffer, 0); // "3" ((12 & 12) / 4)

// Multi-byte
eval_value("i(b{1,2})", &buffer, 0);         // "1296" (0x0510 big-endian)

// Power operation
eval_value("i(p{b{1},2})", &buffer, 0);      // "25" (5^2)
```

### Float Formulas

```rust
use eval::eval_value;

let buffer = vec![0x0A, 0x14]; // 10, 20

// Average with 2 decimals
eval_value("f((b{0}+b{1})/2.0)", &buffer, 2);  // "15.00"

// Percentage
eval_value("f(b{0}*0.15)", &buffer, 2);        // "1.50"

// Scale value
eval_value("f(b{1}*191.25/255)", &buffer, 2);  // "15.00"
```

### Conditional Checks

```rust
use eval::eval_check;

let buffer = vec![0x0C]; // 12

// Range check
eval_check("i", "b{0}?>=10", &buffer);     // true
eval_check("i", "b{0}?<=20", &buffer);     // true

// Bit mask check
eval_check("i", "b{0}&$04?==$04", &buffer); // true (bit 2 is set)

// Expression check
eval_check("i", "(b{0}/2)?==6", &buffer);  // true (12/2 = 6)
```

## Best Practices

1. **Use lowercase type indicators** (`i` or `f`) as standard - both cases are supported
2. **Always use explicit parentheses** in the formula: `i(...)` or `f(...)`
3. **Use descriptive variable names** in your code when building formulas
4. **Validate buffer sizes** before calling eval_value/eval_check
5. **Handle errors** appropriately - all functions return Result types
6. **Use appropriate types** - bitwise operands in float formulas must be whole numbers
7. **Format floats** with appropriate decimal places for your use case
8. **Test edge cases** - division by zero, buffer out of bounds, etc.

## Error Handling

All parsing and evaluation errors are returned as `Result` types:

```rust
use eval::{eval_value, ParseError};

let buffer = vec![0x05];

match eval_value("i(b{0}/0)", &buffer, 0) {
    Ok(result) => println!("Result: {}", result),
    Err(ParseError::DivisionByZero) => println!("Cannot divide by zero!"),
    Err(e) => println!("Error: {}", e),
}
```

Common errors:
- `InvalidFormulaType` - First character must be 'i' or 'f' (case-insensitive)
- `DivisionByZero` - Attempted to divide by zero
- `BufferOutOfBounds` - Buffer access beyond available data
- `InvalidOperand` - Malformed expression
