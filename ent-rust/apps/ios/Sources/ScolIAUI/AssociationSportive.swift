#if os(iOS)
import ScolIACore
import SwiftUI

let ecranAssociationSportive = EcranDeclare(.associationSportive) { EcranAssociationSportive(modele: $0.modele) }

/// Convocations de l'association sportive (socle 43, PS4) : lecture et réponse ; le reste est sur le web.
struct EcranAssociationSportive: View {
    let modele: AppModele
    @State private var version = 0
    @State private var erreur: String?
    @State private var info: String?

    var body: some View {
        List {
            if let i = info { Text(i).accessibilityAddTraits(.updatesFrequently) }
            if let e = erreur { MessageErreur(texte: e) }
            Chargeur(modele: modele, cle: "association-sportive-\(version)", charger: {
                Lecture(valeur: try await modele.client!.monAssociationSportive(), horsLigne: false, horodatage: Date())
            }) { mes, _ in
                if mes.eleves.allSatisfy({ $0.convocations.isEmpty }) { Text("Aucune convocation. L'adhésion se fait sur le web.") }
                ForEach(mes.eleves) { eleve in
                    ForEach(eleve.convocations) { c in
                        VStack(alignment: .leading, spacing: 4) {
                            Text(c.libelle).font(.headline)
                            Text(eleve.eleveLibelle.isEmpty ? "Élève" : eleve.eleveLibelle)
                            Text("\(dateFr(c.jour)) · \(AssociationSportive.rendezVous(c))").font(.subheadline)
                            Text(AssociationSportive.libelleReponse(c)).font(.footnote).foregroundStyle(.secondary)
                            if let r = c.resultat { Text("Résultat de l'équipe : \(r)") }
                            if let p = c.performance { Text("Résultat individuel : \(p)") }
                            if c.repondable {
                                HStack {
                                    Button("Présent") { repondre(c.id, "confirme") }
                                    Button("Indisponible") { repondre(c.id, "indisponible") }
                                }
                                .buttonStyle(.borderless)
                            }
                        }
                        .accessibilityElement(children: .contain)
                    }
                }
            }
        }
        .navigationTitle("Association sportive")
    }

    private func repondre(_ id: String, _ reponse: String) {
        erreur = nil
        Task { @MainActor in
            do {
                try await modele.cles.executer("as-reponse:\(id):\(reponse)") { k in
                    try await modele.client!.repondreConvocationSportive(id, reponse: reponse, cle: k)
                }
                info = "Réponse enregistrée."
                version += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}
#endif
