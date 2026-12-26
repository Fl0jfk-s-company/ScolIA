#if os(iOS)
import ScolIACore
import SwiftUI

let ecranPaieCompteurs = EcranDeclare(.paieCompteurs) { EcranPaieCompteurs(modele: $0.modele) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

private func ouvertSinon<T>(_ vide: T, _ lire: () async throws -> T) async throws -> T {
    do { return try await lire() } catch ErreurApi.interdit { return vide } catch ErreurApi.introuvable { return vide }
}

/// « Mes congés et mon contrat » (socle 49, RH-M1), miroir de `PaieCompteurs.kt` : mes soldes de congés et mes contrats,
/// en lecture seule. Le serveur ne rend que ce qui me concerne, aucune rémunération. Rien n'est gardé hors ligne.
struct EcranPaieCompteurs: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "paie-soldes", charger: {
                direct(try await ouvertSinon([MonSolde]()) { try await modele.client!.paieMesSoldes() })
            }) { l, _ in
                Section("Mes compteurs") {
                    if l.isEmpty { Text(PaieCompteurs.aucunSolde) }
                    ForEach(l) { s in Ligne(titre: s.libelle, detail: "", droite: PaieCompteurs.solde(s)) }
                    Text(PaieCompteurs.aideConge).font(Academie.police(.footnote))
                }
            }
            Chargeur(modele: modele, cle: "paie-contrats", charger: {
                direct(try await ouvertSinon([MonContratRh]()) { try await modele.client!.paieMesContrats() })
            }) { l, _ in
                Section("Mes contrats") {
                    let v = PaieCompteurs.visibles(l)
                    if v.isEmpty { Text(PaieCompteurs.aucunContrat) }
                    ForEach(v) { c in Ligne(titre: PaieCompteurs.libelleType(c.typeContrat), detail: PaieCompteurs.periode(c), droite: PaieCompteurs.libelleEtat(c.etat)) }
                }
            }
        }
        .navigationTitle("Congés et contrat")
    }
}
#endif
