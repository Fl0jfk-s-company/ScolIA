#if os(iOS)
import ScolIACore
import SwiftUI

let ecranMesMissions = EcranDeclare(.mesMissions) { EcranMesMissions(modele: $0.modele) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

private func ouvertSinon<T>(_ vide: T, _ lire: () async throws -> T) async throws -> T {
    do { return try await lire() } catch ErreurApi.interdit { return vide } catch ErreurApi.introuvable { return vide }
}

/// Mes missions et mes pouvoirs de signature (personnels, socle 6, P4 et P6), miroir de `MesMissions.kt` : lecture de ce qui
/// concerne l'agent connecté. Nommer une mission, déléguer, organiser un intérim et révoquer restent sur le web. Aucun cache.
struct EcranMesMissions: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "mes-missions", charger: {
                direct(try await ouvertSinon([MissionMoi]()) { try await modele.client!.mesMissions() })
            }) { l, _ in
                Section("Mes missions") {
                    let m = MesMissions.triMissions(l)
                    if m.isEmpty { Text("Aucune mission.").accessibilityIdentifier("missions-vide") }
                    ForEach(m) { x in
                        VStack(alignment: .leading, spacing: 4) {
                            Ligne(titre: x.typeLibelle, detail: MesMissions.ligneMission(x), droite: MesMissions.etatMission(x))
                            if !x.droitsAppliques { Text("Aucun droit n'est rattaché à cette mission.").font(Academie.police(.footnote)) }
                        }
                    }
                }
            }
            Chargeur(modele: modele, cle: "mes-pouvoirs-signature", charger: {
                direct(try await ouvertSinon([PouvoirSignature]()) { try await modele.client!.mesPouvoirsSignature() })
            }) { l, _ in
                Section("Mes pouvoirs de signature") {
                    let p = MesMissions.triPouvoirs(l)
                    if p.isEmpty { Text("Aucun pouvoir de signature.").accessibilityIdentifier("pouvoirs-vide") }
                    ForEach(p) { x in
                        VStack(alignment: .leading, spacing: 4) {
                            Ligne(titre: MesMissions.origineSignature(x.origine), detail: "\(MesMissions.documents(x)) · \(MesMissions.periode(x.du, x.au))", droite: MesMissions.etatPouvoir(x))
                            if let f = x.formule, !f.isEmpty { Text(f).font(Academie.police(.footnote)) }
                        }
                    }
                }
            }
            Text("Les nominations, délégations et intérims se gèrent sur le web.").font(Academie.police(.footnote))
        }
        .navigationTitle("Missions et signatures")
    }
}
#endif
