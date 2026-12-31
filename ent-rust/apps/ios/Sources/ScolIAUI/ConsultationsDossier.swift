#if os(iOS)
import ScolIACore
import SwiftUI

let ecranConsultationsDossier = EcranDeclare(.consultationsDossier) { EcranConsultationsDossier(modele: $0.modele) }

// Famille et élève (socle 27, §18.3), miroir de `ConsultationsDossier.kt` (Android). Rien en cache hors ligne.

struct EcranConsultationsDossier: View {
    let modele: AppModele

    var body: some View {
        List {
            Section { Text(ConsultationsDossier.mention).font(Academie.police(.footnote)) }
            Chargeur(modele: modele, cle: "consultations-dossier", charger: {
                Lecture(valeur: try await modele.client!.consultationsDossier(), horsLigne: false, horodatage: Date())
            }) { vue, _ in
                if vue.dossiers.isEmpty { Text(ConsultationsDossier.aucun) }
                ForEach(vue.dossiers) { d in
                    Section(ConsultationsDossier.titre(d)) {
                        Text(ConsultationsDossier.synthese(d.total))
                        ForEach(d.jours, id: \.jour) { j in
                            Text(DroitsDonnees.dateFr(j.jour)).font(Academie.police(.headline))
                            ForEach(Array(j.lignes.enumerated()), id: \.offset) { _, l in
                                VStack(alignment: .leading, spacing: 2) {
                                    Text("\(ConsultationsDossier.heure(l.le)) · \(ConsultationsDossier.qui(l))").font(Academie.police(.callout))
                                    Text(ConsultationsDossier.quoi(l)).font(Academie.police(.footnote)).foregroundStyle(.secondary)
                                }
                                .accessibilityElement(children: .combine)
                            }
                        }
                    }
                }
            }
        }
        .navigationTitle("Qui a consulté le dossier")
    }
}
#endif
