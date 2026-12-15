#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Déclaration de l'écran du module « Surveillance d'examen » (une ligne dans `RegistreEcrans`).
let ecranSurveillanceExamen = EcranDeclare(.surveillanceExamen) { EcranSurveillanceExamen(modele: $0.modele) }

/// Surveillance d'examen (socle 38, EX16), miroir de `SurveillanceExamen.kt` : le surveillant voit ses salles, pointe les
/// candidats, note les sorties et signale un incident. Le serveur juge ; les aménagements n'apparaissent que sous forme de
/// codes de mesures. Aucun cache hors ligne : une coupure empêche l'action et le dit.
struct EcranSurveillanceExamen: View {
    let modele: AppModele
    @State private var choisie: MaSurveillance?

    var body: some View {
        Group {
            if let s = choisie {
                SalleSurveillance(modele: modele, surveillance: s) { choisie = nil }
            } else {
                List {
                    Section("Mes surveillances") {
                        Chargeur(modele: modele, cle: "mes-surveillances-examen", charger: {
                            direct(SurveillanceExamens.ordonner(try await modele.client!.mesSurveillancesExamen()))
                        }) { liste, _ in
                            if liste.isEmpty { Text("Aucune surveillance d'examen ne t'est confiée.") }
                            ForEach(liste) { s in
                                Button { choisie = s } label: {
                                    Ligne(titre: SurveillanceExamens.titre(s), detail: SurveillanceExamens.detail(s))
                                }
                            }
                        }
                    }
                }
                .navigationTitle("Surveillance d'examen")
            }
        }
        .masqueSiCapture()
    }
}

private struct SalleSurveillance: View {
    let modele: AppModele
    let surveillance: MaSurveillance
    let retour: () -> Void
    @State private var rechargement = 0
    @State private var erreur: String?
    @State private var enCours = false
    @State private var natureIncident = "autre"
    @State private var descriptionIncident = ""
    @State private var confirmerIncident = false
    @State private var incidentSignale = false

    private func agir(_ travail: @escaping () async throws -> Void) {
        enCours = true
        erreur = nil
        Task { @MainActor in
            defer { enCours = false }
            do {
                try await travail()
                rechargement += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch ErreurApi.horsLigne {
                erreur = "Pas de réseau : l'action n'est pas enregistrée. Réessaie quand la connexion revient."
            } catch {
                erreur = error.localizedDescription
            }
        }
    }

    var body: some View {
        List {
            Section {
                Button("Retour à mes surveillances") { retour() }
                Text(SurveillanceExamens.detail(surveillance)).font(.subheadline)
            }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Section("Candidats") {
                Chargeur(modele: modele, cle: "appel-examen-\(surveillance.salleEpreuveId)#\(rechargement)", charger: {
                    direct(SurveillanceExamens.ordonnerAppel(try await modele.client!.appelSalleExamen(surveillance.salleEpreuveId)))
                }) { lignes, _ in
                    Text(SurveillanceExamens.resume(lignes)).font(.footnote)
                    if lignes.isEmpty { Text("Aucun candidat dans cette salle.") }
                    ForEach(lignes) { c in
                        VStack(alignment: .leading, spacing: 6) {
                            Ligne(titre: "Table \(c.numeroTable) · \(SurveillanceExamens.nomComplet(c))",
                                  detail: SurveillanceExamens.libelleStatut(c.statut) + (c.sortieLe != nil ? " · sorti" : ""))
                            if !c.mesures.isEmpty {
                                Text("Mesures : " + c.mesures.map(SurveillanceExamens.libelleMesure).joined(separator: ", "))
                                    .font(.footnote).foregroundStyle(.secondary)
                            }
                            HStack {
                                ForEach(SurveillanceExamens.statuts) { st in
                                    Button(st.libelle) {
                                        agir { try await modele.client!.emargerCandidat(c.candidatId, statut: st.code) }
                                    }
                                    .buttonStyle(.bordered)
                                    .disabled(enCours || c.statut == st.code)
                                }
                            }
                            if SurveillanceExamens.peutSortir(c) {
                                HStack {
                                    Button("Copie rendue") {
                                        agir { try await modele.client!.sortieCandidat(c.candidatId, copieRendue: true, abandon: false) }
                                    }
                                    .buttonStyle(.bordered)
                                    Button("Abandon") {
                                        agir { try await modele.client!.sortieCandidat(c.candidatId, copieRendue: false, abandon: true) }
                                    }
                                    .buttonStyle(.bordered)
                                }
                                .disabled(enCours)
                            }
                        }
                    }
                }
            }
            Section("Signaler un incident") {
                if incidentSignale { Text("Incident signalé à l'organisation.").font(.footnote) }
                Picker("Nature", selection: $natureIncident) {
                    ForEach(SurveillanceExamens.naturesIncident) { Text($0.libelle).tag($0.code) }
                }
                TextField("Ce qui s'est passé", text: $descriptionIncident, axis: .vertical)
                if let e = SurveillanceExamens.erreurIncident(descriptionIncident), !descriptionIncident.isEmpty {
                    Text(e).font(.footnote).foregroundStyle(.red)
                }
                Button("Signaler") { confirmerIncident = true }
                    .disabled(enCours || SurveillanceExamens.erreurIncident(descriptionIncident) != nil)
            }
        }
        .confirmationDialog("Signaler cet incident ?", isPresented: $confirmerIncident, titleVisibility: .visible) {
            Button("Signaler") {
                let corps = SurveillanceExamens.corpsIncident(salleEpreuveId: surveillance.salleEpreuveId, nature: natureIncident, description: descriptionIncident)
                agir {
                    _ = try await modele.client!.signalerIncidentExamen(surveillance.epreuveId, corps)
                    descriptionIncident = ""
                    incidentSignale = true
                }
            }
        } message: {
            Text("L'organisation de l'examen en sera informée.")
        }
        .navigationTitle(SurveillanceExamens.titre(surveillance))
    }
}
#endif
