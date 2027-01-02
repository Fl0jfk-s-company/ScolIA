#if os(iOS)
import ScolIACore
import SwiftUI

let ecranEspaceDelegues = EcranDeclare(.espaceDelegues) { EcranEspaceDelegues(modele: $0.modele) }

/// Miroir d'`EspaceDelegues.kt`.
struct EcranEspaceDelegues: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "espace-delegues", charger: { () async throws -> Lecture<[EspaceClasse]> in
                Lecture(valeur: try await modele.client!.espacesDelegues(), horsLigne: false, horodatage: Date())
            }) { espaces, recharger in
                if espaces.isEmpty { Text("Aucune classe pour l'instant.") }
                ForEach(espaces) { e in ClasseDeleguee(modele: modele, espace: e, fait: recharger) }
            }
        }
        .navigationTitle("Délégués et classe")
    }
}

private struct ClasseDeleguee: View {
    let modele: AppModele
    let espace: EspaceClasse
    let fait: () -> Void
    @State private var texte = ""

    var body: some View {
        Section("Classe \(espace.classe)") {
            ForEach(espace.messages) { m in
                VStack(alignment: .leading) {
                    Text("\(m.auteur), le \(VoyagesGestes.dateHeure(m.creeLe))").font(Academie.police(.footnote))
                    Text(m.texte)
                    if m.enAttente { Text("En attente de validation").font(Academie.police(.footnote)) }
                    if espace.peutModerer {
                        if m.enAttente {
                            BoutonEnvoi(modele: modele, id: "delegues-valider-\(m.id)", libelle: "Valider",
                                        intention: EspaceDelegues.intentionDecision(m.id, true), fait: "Message validé.") { k in
                                try await modele.client!.deciderMessageClasse(m.id, valider: true, cle: k)
                                fait()
                            }
                        }
                        BoutonEnvoi(modele: modele, id: "delegues-ecarter-\(m.id)", libelle: "Écarter",
                                    intention: EspaceDelegues.intentionDecision(m.id, false), fait: "Message écarté.") { k in
                            try await modele.client!.deciderMessageClasse(m.id, valider: false, cle: k)
                            fait()
                        }
                    }
                }
            }
            TextField("Écrire à la classe", text: $texte, axis: .vertical).frame(minHeight: 44)
            if let t = EspaceDelegues.message(texte) {
                BoutonEnvoi(modele: modele, id: "delegues-envoi-\(espace.classeId)", libelle: "Envoyer",
                            intention: EspaceDelegues.intentionEnvoi(espace.classeId, t), fait: "Message envoyé.") { k in
                    try await modele.client!.ecrireClasse(espace.classeId, t, cle: k)
                    texte = ""
                    fait()
                }
            }
        }
    }
}
#endif
