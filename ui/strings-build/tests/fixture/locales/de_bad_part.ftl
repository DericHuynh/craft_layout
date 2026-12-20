# German for the task list.
Title = Aufgaben in { -list(case: "dative") }
    .tooltip = Alle Aufgaben
Due = Fällig { $0 }
Open = { $0 ->
    [one] { $0 } offene Aufgabe
   *[other] { $0 } offene Aufgaben
}
Assigned = { $0 } hat { $1 ->
    [one] eine Aufgabe
   *[other] { $1 } Aufgaben
}
Archive = { $0 } archivieren
    .tooltip = { $0 } erledigte Aufgaben ins Archiv verschieben
    .access-key = A

# A term: a shared noun, with the forms German needs.
-list = { $case ->
   *[nominative] die Liste
    [dative] der Liste
}
    .gender = feminine
