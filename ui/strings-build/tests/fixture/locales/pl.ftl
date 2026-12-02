# Polish: three forms for a count.
Title = Zadania
Due = Termin { $0 }
Open = { $0 ->
    [one] { $0 } otwarte zadanie
    [few] { $0 } otwarte zadania
   *[many] { $0 } otwartych zadań
}
Assigned = { $0 } ma { $1 }
Archive = Archiwizuj { $0 }
    .tooltip = Przenieś { $0 ->
        [one] { $0 } ukończone zadanie
        [few] { $0 } ukończone zadania
       *[many] { $0 } ukończonych zadań
    } do archiwum
    .access-key = A
