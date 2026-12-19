#if os(iOS)
import ScolIACore
import SwiftUI

// Structure (socle 5), lecture seule, miroir de `StructureMobile.kt` : mes classes et mes groupes, puis les jours de
// fermeture à venir. Aucune gestion de structure sur mobile (D-003). Le serveur juge : sans le droit de lire le référentiel,
// la section calendrier se replie.

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

private func aujourdHuiISO(plusJours: Int = 0) -> String {
    var c = Calendar(identifier: .gregorian)
    c.timeZone = TimeZone.current
    let f = DateFormatter()
    f.calendar = c
    f.locale = Locale(identifier: "en_US_POSIX")
    f.dateFormat = "yyyy-MM-dd"
    return f.string(from: c.date(byAdding: .day, value: plusJours, to: Date()) ?? Date())
}

struct EcranMesClasses: View {
    let modele: AppModele
    private let jour = aujourdHuiISO()

    var body: some View {
        List {
            Section("Mes classes et mes groupes") {
                Chargeur(modele: modele, cle: "mes-enseignements-\(jour)", charger: { direct(try await modele.client!.mesEnseignements(jour)) }) { liste, _ in
                    if liste.isEmpty { Text("Aucun enseignement cette année.") }
                    ForEach(liste) { e in Ligne(titre: StructureMobile.titre(e), detail: StructureMobile.detail(e)) }
                }
            }
            Section("Fermetures à venir") {
                Chargeur(modele: modele, cle: "calendrier-\(jour)", charger: {
                    do {
                        let jours = try await modele.client!.calendrierEtablissement(du: jour, au: aujourdHuiISO(plusJours: StructureMobile.horizonJours))
                        return direct(Optional(StructureMobile.periodes(jours)))
                    } catch ErreurApi.interdit {
                        return direct(Optional<[PeriodeFermee]>.none)
                    }
                }) { periodes, _ in
                    if let periodes {
                        if periodes.isEmpty { Text("Aucune fermeture dans les \(StructureMobile.horizonJours) prochains jours.") }
                        ForEach(periodes, id: \.self) { p in
                            Ligne(titre: p.libelle.isEmpty ? StructureMobile.libelleKind(p.kind) : p.libelle,
                                  detail: StructureMobile.quand(p, dateFr: dateFr), droite: StructureMobile.libelleKind(p.kind))
                        }
                    } else {
                        Text("Calendrier non disponible.")
                    }
                }
            }
        }
        .navigationTitle("Mes classes")
    }
}
#endif
