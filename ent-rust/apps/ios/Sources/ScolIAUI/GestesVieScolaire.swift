#if os(iOS)
import ScolIACore
import SwiftUI

// Morceaux communs aux gestes de vie scolaire : chercher un élève, envoyer en gérant les erreurs.

/// Recherche puis choix d'un élève ; l'élève choisi s'affiche avec « Changer ».
struct ChoixEleve: View {
    let modele: AppModele
    @Binding var eleve: EleveCherche?
    let prefixe: String
    @State private var saisie = ""
    @State private var terme = ""

    var body: some View {
        if let e = eleve {
            Text(AccidentEleve.nomComplet(e)).font(.headline)
            Button("Changer") { eleve = nil }
        } else {
            TextField("Nom de l'élève", text: $saisie).autocorrectionDisabled().onSubmit { terme = saisie }
                .accessibilityIdentifier("\(prefixe)-recherche")
            Button("Chercher") { terme = saisie }.disabled(saisie.trimmingCharacters(in: .whitespaces).count < 2)
            if !terme.isEmpty {
                Chargeur(modele: modele, cle: "\(prefixe)-eleves#\(terme)", charger: {
                    Lecture(valeur: try await modele.client!.chercherEleves(terme), horsLigne: false, horodatage: Date())
                }) { liste, _ in
                    if liste.isEmpty { Text("Aucun élève trouvé.") }
                    ForEach(liste.prefix(20)) { e in
                        Button(AccidentEleve.nomComplet(e)) { eleve = e }
                    }
                }
            }
        }
    }
}

/// Exécute une écriture et traduit les erreurs communes ; rend `nil` si tout s'est bien passé, sinon le message.
@MainActor
func executerGeste(_ modele: AppModele, coupure: String, _ geste: () async throws -> Void) async -> String? {
    do {
        try await geste()
        return nil
    } catch ErreurApi.nonAuthentifie {
        modele.sessionPerdue()
        return nil
    } catch ErreurApi.appliTropAncienne(let m) {
        modele.miseAJourRequise = m
        return m
    } catch ErreurApi.horsLigne {
        return coupure
    } catch is CancellationError {
        return nil
    } catch {
        return error.localizedDescription
    }
}
#endif
