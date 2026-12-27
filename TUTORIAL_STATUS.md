# Edutor – stan tutoriala EduSel

Punkt wyjścia: Edutor 0.0.22, 2026-12-27. Dokument roboczy aktualizowany
wraz z rozwojem Edutora. Służy planowaniu ćwiczeń i rozróżnia braki
implementacji od braków tutoriala. Nie zastępuje REQUIREMENTS.md
ani COMMAND_CATALOG.md i nie wprowadza nowych wymagań.

Porównanie z oryginalnym tutorialem Helixa (rewizja
`ffcec2edeb996a0169ca50e5d3e707cf1a1fb4b4`) oraz z kodem, wymaganiami,
katalogiem poleceń i raportem testów Edutora. Referencyjny profil: EduSel.
Skróty Helixa są informacyjne, nie stanowią propozycji ich skopiowania.

Status:
- **Gotowe** — implementacja i ćwiczenie istnieją.
- **Tutorial** — implementacja istnieje, brakuje ćwiczenia.
- **Brak skrótu** — operacja silnika jest dostępna, brak bezpośredniego
  skrótu w EduSel.
- **Brak** — funkcjonalność wymaga implementacji.
- **Uproszczenie** — świadoma różnica; nie jest brakiem do uzupełnienia.
- **Opcjonalne** — brak odpowiednika lub ćwiczenia, decyzja o wprowadzeniu
  nie została podjęta.

## 1. Ruchy i zaznaczanie

| Helix | Edutor (EduSel) | Stan tutoriala / implementacji |
| --- | --- | --- |
| h j k l | h j k l | Gotowe |
| w W b B e E | w W b B e E | Gotowe |
| 2w, 3e, 2b | Liczniki dla w W b B e E | Gotowe (1.4) |
| v – tryb SELECT | Automatyczne zaznaczanie, v, x, X | Uproszczenie |
| ; – usuwanie zaznaczeń | Esc | Gotowe |
| Alt+; – odwrócenie kierunku zaznaczenia | Brak osobnej operacji | Opcjonalne |
| x – zaznaczanie linii | x, X, Nx, N,Mx | Gotowe |
| f F t T | f F t T (w bieżącej linii) | Gotowe; ograniczenie świadome |
| Ctrl+s – ręczne zapamiętanie skoku | Automatyczna historia skoków | Uproszczenie |
| Ctrl+o, Ctrl+i | gb, gf | Gotowe |
| gw – skoki przez etykiety | Brak | Opcjonalne |
| Alt+. – ponowienie f/t | Brak odrębnego skrótu | Opcjonalne |

Esc w NORMAL pozostawia główny kursor; wyjście z INSERT zachowuje
kursory edycyjne. Nie przywracamy osobnego trybu SELECT tylko dla zgodności
z Helixem.

## 2. Edycja tekstu i kodu

| Helix | Edutor (EduSel) | Stan tutoriala / implementacji |
| --- | --- | --- |
| i a I A | i a I A | Gotowe |
| o O | o O | Gotowe |
| d c | d c | Gotowe |
| Usuwanie i zmiana linii | x, Nx + d/c | Gotowe |
| r – zamiana znaku | r | Gotowe |
| r – zamiana wszystkich zaznaczonych znaków | r, zachowuje końce linii | Gotowe (2.1) |
| u U | u U, także liczniki | Gotowe |
| J – łączenie linii | Niezaimplementowane | Brak |
| > – zwiększanie wcięcia | Planowany Tab | Brak |
| < – zmniejszanie wcięcia | Planowany Shift+Tab | Brak |
| \` – małe litery | Planowane Space l | Brak |
| Alt+\` – wielkie litery | Planowane Space u | Brak |
| ~ – odwrócenie wielkości liter | Planowane ~ | Brak |
| . – powtarzanie ostatniej zmiany | Niezaimplementowane | Brak |
| Ctrl+a / Ctrl+x – zmiana liczby | Niezaimplementowane | Opcjonalne |
| Komentowanie pojedynczych i wielu linii | Space c | Gotowe |
| Komentowanie mieszanych bloków | Space c | Gotowe (4.3) |

## 3. Schowek

| Helix | Edutor (EduSel) | Stan tutoriala / implementacji |
| --- | --- | --- |
| y – kopiowanie wewnętrzne | y – kopiowanie do obu schowków | Gotowe |
| Space y – kopiowanie systemowe | Zawarte w y | Uproszczenie |
| p P | p P | Gotowe |
| Wklejanie systemowe | Space p, Space P | Gotowe |
| Rejestry nazwane | Historia schowka Space h | Uproszczenie |
| Alt+d / Alt+c – zachowanie zawartości schowka | d/c aktualizują schowek wewnętrzny, nie systemowy; historia zachowuje poprzednie kopie | Uproszczenie |
| R – zastąpienie zaznaczenia ze schowka | Silnik obsługuje InternalReplace, brak skrótu EduSel | Brak skrótu |

## 4. Wyszukiwanie

| Helix | Edutor (EduSel) | Stan tutoriala / implementacji |
| --- | --- | --- |
| / | / | Gotowe |
| n N | n N | Gotowe |
| ? – rozpoczęcie wyszukiwania wstecz | / oraz N | Uproszczenie |
| s – zaznaczanie dopasowań | /, s | Gotowe |
| Zakres wyszukiwania ograniczony zaznaczeniem | Zaimplementowane | Gotowe |
| Jednoczesna zmiana dopasowań | s, c | Gotowe |
| Regex | Obecnie wyszukiwanie literalne | Brak |
| * – wyszukiwanie zaznaczonego tekstu | Brak bezpośredniej operacji | Brak |
| Stopniowe dodawanie dopasowań | Pojedyncze lub wszystkie | Brak |

## 5. Edycja wieloliniowa i wielokursorowa

| Helix | Edutor (EduSel) | Stan tutoriala / implementacji |
| --- | --- | --- |
| Edycja wielokursorowa | Zaimplementowana | Gotowe |
| Dodawanie tekstu na początku/końcu linii | I, A | Gotowe |
| Edycja dopasowań w różnych kolumnach | /, s, i/a/c | Gotowe |
| C – dodanie kursora poniżej | Przewidziane w wymaganiach | Brak |
| Alt+C – dodanie kursora powyżej | Przewidziane w wymaganiach | Brak |
| & – wyrównywanie zaznaczeń | Planowane & | Brak |
| Alt+s – rozdzielenie bloku na zaznaczenia linii | Niezaimplementowane | Brak |
| Usuwanie dodatkowych zaznaczeń | Esc w NORMAL | Gotowe |
| ( / ) – aktywne zaznaczenie | Brak bezpośredniej operacji | Brak |
| Alt+, – usuwanie wybranego zaznaczenia | Niezaimplementowane | Brak |
| Cykliczna zamiana zawartości zaznaczeń | Niezaimplementowane | Opcjonalne |
| S – rozdzielanie zaznaczeń przez regex | Niezaimplementowane | Opcjonalne |

## 6. Nawiasy i ograniczniki

| Helix | Edutor (EduSel) | Stan tutoriala / implementacji |
| --- | --- | --- |
| mi – wnętrze | mi | Gotowe |
| ma – wraz z ogranicznikami | ma | Gotowe |
| Zagnieżdżone ograniczniki | Zaimplementowane | Gotowe |
| mm – skok do pasującego nawiasu | Planowane mm | Brak |
| ms – otaczanie zaznaczenia | Przewidziane w wymaganiach | Brak |
| md – usuwanie ograniczników | Niezaimplementowane | Brak |
| mr – zamiana ograniczników | Niezaimplementowane | Brak |

## 7. Pliki, dokumenty i okna

| Helix | Edutor (EduSel) | Stan tutoriala / implementacji |
| --- | --- | --- |
| Otwieranie, zapis, zamykanie | Zaimplementowane | Gotowe |
| Przełączanie dokumentów | gn, gp | Gotowe |
| Otwieranie pliku z konsoli | ed PLIK (Linux), edutor PLIK (Windows) | Gotowe (5.5) |
| Selektor plików | :o Tab | Gotowe |
| Rozmyte wyszukiwanie plików | Kontekstowy selektor ścieżek | Opcjonalne |
| Podział okna w pionie/poziomie | Przewidziany w wymaganiach | Brak |
| Przełączanie paneli | Planowane gz, gu | Brak |
| Ten sam dokument w dwóch panelach | Niezaimplementowane | Brak |
| Zamykanie i reorganizacja paneli | Niezaimplementowane | Brak |

## 8. Makra

| Helix | Edutor (EduSel) | Stan tutoriala / implementacji |
| --- | --- | --- |
| Q – nagrywanie makr | Niezaimplementowane | Opcjonalne |
| q – odtwarzanie makr | Niezaimplementowane | Opcjonalne |

## 9. Lista prac

### Przed wydaniem: ćwiczenia dla istniejących funkcji

- [x] Liczniki ruchów Nw, NW, Nb, NB, Ne, NE (1.4).
- [x] Zamiana całego zaznaczenia przez r (2.1).
- [x] Komentowanie mieszanych bloków (4.3).
- [x] Otwieranie pliku z konsoli (5.5).
- [x] Lokalna kompilacja i testy na Linuksie oraz Windowsie dla
  zatwierdzonego commita 73a0904 (0.0.22).
- [x] Użytkownik potwierdził działanie zaktualizowanego tutoriala na Linuksie.
- [ ] Ręczne przejście nowych ćwiczeń na Windowsie.
- [ ] Weryfikacja pakietów i publikacja rozwojowego wydania 0.0.23.

Status Gotowe oznacza dopisane ćwiczenie istniejącej operacji, nie
potwierdzenie ręcznego przejścia każdego ćwiczenia na obu systemach.

### Po wydaniu: proponowana kolejność, do weryfikacji z wymaganiami

1. Łączenie linii.
2. Zwiększanie i zmniejszanie wcięć.
3. Zmiana wielkości liter.
4. Bezpośredni skrót zastępowania zaznaczenia ze schowka.
5. Powtarzanie ostatniej zmiany.
6. Operacje na nawiasach.
7. Dodawanie kursorów powyżej i poniżej.
8. Rozdzielanie zaznaczeń na linie.
9. Wyrównywanie zaznaczeń.
10. Zarządzanie pojedynczymi zaznaczeniami.
11. Wyszukiwanie zaznaczonego tekstu.
12. Stopniowe dodawanie dopasowań.
13. Wyrażenia regularne.
14. Dzielone okna.

Przy każdej zmianie najpierw sprawdzić wymagania i kod. Aktualizować
status dopiero po dopisaniu stosownego ćwiczenia lub udokumentowaniu
implementacji. Testy i kompilację przeprowadza użytkownik lokalnie.
