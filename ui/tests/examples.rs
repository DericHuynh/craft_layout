//! The examples in `examples/`, run: each drives itself as a user would
//! and checks what it shows, so an example that stops working fails here.

#[path = "../examples/counter.rs"] mod counter;
#[path = "../examples/todo.rs"] mod todo;
#[path = "../examples/form.rs"] mod form;
#[path = "../examples/data_table.rs"] mod data_table;
#[path = "../examples/canvas_editor.rs"] mod canvas_editor;

#[test] fn counter() { counter::main() }
#[test] fn todo() { todo::main() }
#[test] fn form() { form::main() }
#[test] fn data_table() { data_table::main() }
#[test] fn canvas_editor() { canvas_editor::main() }
