#if os(iOS)
import ScolIACore
import SwiftUI

/// Examens de l'enfant (socle 38), miroir de `Examens.kt`, en lecture seule : convocations, certifications, cérémonie de
/// remise. L'accord de publication, l'opposition au droit à l'image et la réponse à l'invitation se font sur le web.
/// Rien en cache hors ligne (résultats, aménagements).
struct EcranExamens: View {
    let modele: AppModele

    var body: some View {
        AvecEnfants(modele: modele) { enfant in
            List {
                Section("Convocations") {
                    Chargeur(modele: modele, cle: "convocations-examens", charger: {
                        Lecture(valeur: try await modele.client!.mesConvocationsExamens(), horsLigne: false, horodatage: Date())
                    }) { toutes, _ in
                        let l = Examens.convocationsDe(enfant.id, toutes)
                        if l.isEmpty { Text("Aucune convocation pour \(enfant.prenom).") }
                        ForEach(Array(l.enumerated()), id: \.offset) { _, c in
                            VStack(alignment: .leading) {
                                Ligne(titre: c.libelle, detail: Examens.detailConvocation(c))
                                ForEach(Examens.complementsConvocation(c), id: \.self) { Text($0).font(.footnote).foregroundStyle(.secondary) }
                            }
                        }
                    }
                }
                Section("Oraux") {
                    Chargeur(modele: modele, cle: "oraux-examens", charger: {
                        Lecture(valeur: Examens.ordonnerPassagesOraux(try await modele.client!.mesPassagesOraux()), horsLigne: false, horodatage: Date())
                    }) { passages, _ in
                        if passages.isEmpty { Text("Aucun passage d'oral prévu.") }
                        ForEach(Array(passages.enumerated()), id: \.offset) { _, p in
                            Ligne(titre: "Passage d'oral", detail: Examens.detailPassageOral(p), droite: Examens.libelleEtatPassageOral(p.etat))
                        }
                        if !passages.isEmpty { Text(Examens.mentionOraux).font(.footnote).foregroundStyle(.secondary) }
                    }
                }
                Section("Certifications") {
                    Chargeur(modele: modele, cle: "certifications-\(enfant.id)", charger: {
                        Lecture(valeur: Examens.ordonnerPassages(try await modele.client!.certificationsEleve(enfant.id)), horsLigne: false, horodatage: Date())
                    }) { passages, _ in
                        if passages.isEmpty { Text("Aucun passage de certification pour \(enfant.prenom).") }
                        ForEach(passages) { p in
                            Ligne(titre: p.certification, detail: Examens.detailPassage(p), droite: Examens.libelleResultat(p.resultat))
                        }
                    }
                }
                Section("Cérémonie de remise") {
                    Chargeur(modele: modele, cle: "invitations-\(enfant.id)", charger: {
                        Lecture(valeur: Examens.ordonnerInvitations(try await modele.client!.invitationsEleve(enfant.id)), horsLigne: false, horodatage: Date())
                    }) { invitations, _ in
                        if invitations.isEmpty { Text("Aucune cérémonie ouverte pour \(enfant.prenom).") }
                        ForEach(invitations) { i in
                            VStack(alignment: .leading) {
                                Ligne(titre: i.titre, detail: Examens.detailInvitation(i))
                                ForEach(Examens.decisionsInvitation(i), id: \.self) { Text($0).font(.footnote).foregroundStyle(.secondary) }
                            }
                        }
                    }
                }
                Section { Text(Examens.mentionWeb).font(.footnote).foregroundStyle(.secondary) }
            }
        }
        .navigationTitle("Examens")
        .masqueSiCapture()
    }
}

/// Écran du module (registre).
let ecranExamens = EcranDeclare(.examens) { EcranExamens(modele: $0.modele) }
#endif
