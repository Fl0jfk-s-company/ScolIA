#if os(iOS)
import ScolIACore
import SwiftUI

/// Mes factures (socle 24), miroir de `FacturesFamille.kt`, en lecture seule : solde, échéances, factures, mandats.
/// Rien en cache hors ligne.
struct EcranFactures: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "factures-famille", charger: {
                Lecture(valeur: try await modele.client!.financesFamille(), horsLigne: false, horodatage: Date())
            }) { espace, _ in
                let comptes = espace.comptes ?? []
                if comptes.isEmpty { Text("Aucun compte de facturation à votre nom.") }
                ForEach(Array(comptes.enumerated()), id: \.offset) { _, c in
                    Section(c.foyer ?? "") {
                        Text(FacturesFamille.solde(c))
                        ForEach(Array(FacturesFamille.prochaines(c).enumerated()), id: \.offset) { _, e in
                            Ligne(
                                titre: "\(e.factureNumero ?? "") · \(e.echeance.libelle ?? "")", detail: FacturesFamille.detailEcheance(e),
                                droite: FacturesFamille.date(e.echeance.dateEcheance)
                            )
                        }
                        ForEach(FacturesFamille.visibles(c.factures ?? [])) { f in
                            Ligne(titre: "\(f.numero ?? "") · \(f.libelle ?? "")", detail: FacturesFamille.detailFacture(f))
                        }
                        ForEach(Array((c.mandats ?? []).enumerated()), id: \.offset) { _, m in
                            Text("Mandat \(m.rum ?? "") · \(m.ibanMasque ?? "") · \(m.titulaire ?? "")").font(.footnote)
                        }
                    }
                }
            }
            Section { Text(FacturesFamille.mentionWeb).font(.footnote).foregroundStyle(.secondary) }
        }
        .navigationTitle("Mes factures")
        .masqueSiCapture()
    }
}

/// Écran du module (registre).
let ecranFactures = EcranDeclare(.factures) { EcranFactures(modele: $0.modele) }
#endif
