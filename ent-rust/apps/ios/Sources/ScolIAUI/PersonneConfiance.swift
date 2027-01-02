#if os(iOS)
import ScolIACore
import SwiftUI

private func formatJour() -> DateFormatter {
    let f = DateFormatter()
    f.calendar = Calendar(identifier: .gregorian)
    f.locale = Locale(identifier: "en_US_POSIX")
    f.dateFormat = "yyyy-MM-dd"
    return f
}

/// Chez le titulaire, pour un enfant, miroir de `PersonneConfiance.kt` : rien ne s'affiche à qui n'a pas l'autorité.
struct PersonneDeConfiance: View {
    let modele: AppModele
    let eleveId: String

    var body: some View {
        Chargeur(modele: modele, cle: "confiance-\(eleveId)", charger: { () async throws -> Lecture<PersonnesConfiance?> in
            do {
                return Lecture(valeur: try await modele.client!.personnesConfiance(eleveId), horsLigne: false, horodatage: Date())
            } catch ErreurApi.interdit, ErreurApi.introuvable {
                return Lecture(valeur: nil, horsLigne: false, horodatage: Date())
            }
        }) { lu, recharger in
            if let p = lu, !Confiance.vide(p) {
                Section("Personne de confiance") {
                    Text(Confiance.explication).font(Academie.police(.footnote))
                    ForEach(p.delegations) { a in
                        VStack(alignment: .leading) {
                            Ligne(titre: Confiance.libelleAcces(a), detail: a.natureVisible ? "Le type des réunions lui est montré" : nil)
                            BoutonEnvoi(modele: modele, id: "confiance-retrait-\(a.id)", libelle: "Retirer l'accès de \(a.nom)",
                                        intention: Confiance.intentionRetirer(a.id), fait: "Accès retiré.") { k in
                                try await modele.client!.retirerConfiance(a.id, cle: k)
                                recharger()
                            }
                        }
                    }
                    if p.active {
                        ForEach(p.candidats) { c in
                            ProcheVue(modele: modele, eleveId: eleveId, proche: c, finProposee: p.finProposee, fait: recharger)
                        }
                    }
                }
            }
        }
    }
}

private struct ProcheVue: View {
    let modele: AppModele
    let eleveId: String
    let proche: ProcheConfiance
    let finProposee: String
    let fait: () -> Void
    @State private var fin: Date?
    @State private var nature = false

    var body: some View {
        let jour = fin ?? formatJour().date(from: finProposee) ?? Date()
        let iso = formatJour().string(from: jour)
        VStack(alignment: .leading) {
            Text(proche.nom).font(Academie.police(.headline))
            DatePicker("Jusqu'au", selection: Binding(get: { jour }, set: { fin = $0 }), displayedComponents: .date)
            Toggle(Confiance.nature, isOn: $nature)
            BoutonEnvoi(modele: modele, id: "confiance-ouvrir-\(proche.userId)", libelle: "Lui ouvrir la lecture",
                        intention: Confiance.intentionOuvrir(eleveId, proche.userId, iso, nature), fait: "Accès en lecture ouvert.") { k in
                try await modele.client!.ouvrirConfiance(eleveId, userId: proche.userId, fin: iso, natureVisible: nature, cle: k)
                fait()
            }
        }
    }
}
#endif
