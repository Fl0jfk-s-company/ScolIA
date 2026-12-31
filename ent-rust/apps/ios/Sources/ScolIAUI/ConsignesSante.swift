#if os(iOS)
import ScolIACore
import SwiftUI

let ecranConsignesSante = EcranDeclare(.consignesSante) { EcranConsignesSante(modele: $0.modele, espace: $0.espace) }

// « Consignes de santé » (socle 34, SAN-202), miroir de `ConsignesSante.kt` (Android) : la liste du jour, quoi faire pour chaque
// élève et où est sa trousse. Le serveur juge qui lit quoi et trace chaque lecture ; rien n'est gardé hors ligne.

struct EcranConsignesSante: View {
    let modele: AppModele
    let espace: Espace

    var body: some View {
        List {
            // Les droits ne servent qu'à proposer les bonnes listes ; le serveur juge chaque lecture.
            Chargeur(modele: modele, cle: "consignes-droits", charger: {
                let droits = try await modele.client!.mesDroits()
                return Lecture(valeur: ConsignesSante.audiences(droits, enseigne: espace.enseigne), horsLigne: false, horodatage: Date())
            }) { listes, _ in
                ListesConsignes(modele: modele, listes: listes)
            }
        }
        .navigationTitle("Consignes de santé")
        .masqueSiCapture()
    }
}

private struct ListesConsignes: View {
    let modele: AppModele
    let listes: [AudienceConsignes]
    @State private var choix: String?

    private var audience: String { choix ?? listes.first?.code ?? ConsignesSante.aesh.code }

    var body: some View {
        if listes.count > 1 {
            Picker("Liste", selection: Binding(get: { audience }, set: { choix = $0 })) {
                ForEach(listes) { Text($0.libelle).tag($0.code) }
            }
        }
        Chargeur(modele: modele, cle: "consignes-\(audience)", charger: {
            // Un refus est une réponse : on le dit, sans le présenter comme une panne.
            var liste: ConsignesDuJour?
            do { liste = try await modele.client!.consignesDuJour(audience) } catch ErreurApi.interdit { liste = nil }
            return Lecture(valeur: liste, horsLigne: false, horodatage: Date())
        }) { liste, _ in
            if let l = liste {
                if let m = ConsignesSante.masques(l.masques ?? 0) { Text(m) }
                if (l.eleves ?? []).isEmpty { Text(ConsignesSante.aucune) }
                ForEach(l.eleves ?? []) { e in Ligne(titre: ConsignesSante.nom(e), detail: ConsignesSante.detail(e)) }
            } else {
                Text(ConsignesSante.refus)
            }
        }
        .id(audience)
    }
}
#endif
