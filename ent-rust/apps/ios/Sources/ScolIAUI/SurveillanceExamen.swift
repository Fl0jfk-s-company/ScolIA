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
    @Environment(\.openURL) private var ouvrirSujet
    @State private var choisie: MaSurveillance?
    @State private var version = 0
    @State private var erreur: String?

    private func agir(_ travail: @escaping () async throws -> Void) {
        erreur = nil
        Task { @MainActor in
            do {
                try await travail()
                version += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch ErreurApi.horsLigne {
                erreur = "Pas de réseau : l'action n'est pas enregistrée."
            } catch {
                erreur = error.localizedDescription
            }
        }
    }

    var body: some View {
        Group {
            if let s = choisie {
                SalleSurveillance(modele: modele, surveillance: s) { choisie = nil }
            } else {
                List {
                    if let e = erreur { Section { MessageErreur(texte: e) } }
                    Section("Mes surveillances") {
                        Chargeur(modele: modele, cle: "mes-surveillances-examen#\(version)", charger: {
                            // Les errata sont lus avec la liste : un erratum non lu se voit avant d'ouvrir la salle.
                            // Leur échec ne bloque pas la liste.
                            let errata = (try? await modele.client!.erratasExamen()) ?? []
                            return direct((SurveillanceExamens.ordonner(try await modele.client!.mesSurveillancesExamen()), errata))
                        }) { donnees, _ in
                            let (liste, errata) = donnees
                            if liste.isEmpty { Text("Aucune surveillance d'examen ne t'est confiée.") }
                            ForEach(liste) { s in
                                Button { choisie = s } label: {
                                    let nonLus = SurveillanceExamens.nbNonLus(errata, epreuveId: s.epreuveId)
                                    Ligne(titre: SurveillanceExamens.titre(s),
                                          detail: SurveillanceExamens.detail(s) + (nonLus > 0 ? " · " + SurveillanceExamens.libelleNonLus(nonLus) : "")
                                            + (s.echangeDemande ? " · proposée à la reprise" : ""))
                                }
                                Button(s.echangeDemande ? "Retirer ma proposition" : "Chercher un remplaçant") {
                                    agir { try await modele.cles.executer(SurveillanceExamens.intentionEchange(s.id, demander: !s.echangeDemande)) { k in try await modele.client!.demanderEchange(s.id, demander: !s.echangeDemande, cle: k) } }
                                }
                                .buttonStyle(.bordered)
                            }
                        }
                    }
                    Section("Surveillances à reprendre") {
                        Chargeur(modele: modele, cle: "echanges-examen#\(version)", charger: {
                            direct(try await modele.client!.echangesSurveillance())
                        }) { echanges, _ in
                            if echanges.isEmpty { Text("Aucune pour le moment.") }
                            ForEach(echanges) { e in
                                VStack(alignment: .leading, spacing: 6) {
                                    Ligne(titre: SurveillanceExamens.titreEchange(e), detail: SurveillanceExamens.detailEchange(e))
                                    Button("Je la prends") {
                                        agir { try await modele.cles.executer(SurveillanceExamens.intentionReprise(e.surveillanceId)) { k in try await modele.client!.reprendreSurveillance(e.surveillanceId, cle: k) } }
                                    }
                                    .buttonStyle(.bordered)
                                }
                            }
                        }
                    }
                    // La banque n'est ouverte qu'aux professeurs, à la direction et à la gestion : un refus la laisse vide.
                    Section("Banque de sujets") {
                        Chargeur(modele: modele, cle: "banque-sujets", charger: {
                            // Seul un refus de droit donne une liste vide : une coupure reste signalée.
                            do { return direct(try await modele.client!.banqueSujetsExamens()) }
                            catch ErreurApi.interdit { return direct([SujetBanque]()) }
                        }) { sujets, _ in
                            if sujets.isEmpty { Text("Aucun sujet à consulter.") }
                            ForEach(sujets) { b in
                                VStack(alignment: .leading, spacing: 6) {
                                    Ligne(titre: "\(b.epreuve) · \(b.variante)", detail: [b.matiere, b.session].compactMap { $0 }.joined(separator: " · "))
                                    Button("Télécharger (journalisé)") {
                                        agir {
                                            let lien = try await modele.client!.lienSujetBanque(b.sujetId, cle: UUID().uuidString)
                                            if let u = URL(string: NotesFrais.adresseAbsolue(base: modele.client!.baseURL.absoluteString, url: lien.url)) {
                                                ouvrirSujet(u)
                                            }
                                        }
                                    }
                                    .buttonStyle(.bordered)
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
    @State private var minutesRendues = ""
    @State private var motifInterruption = ""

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
                Text(SurveillanceExamens.detail(surveillance)).font(Academie.police(.subheadline))
            }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Chargeur(modele: modele, cle: "errata-examen-\(surveillance.epreuveId)#\(rechargement)", charger: {
                direct(SurveillanceExamens.erratasEpreuve(try await modele.client!.erratasExamen(), epreuveId: surveillance.epreuveId))
            }) { errata, _ in
                if !errata.isEmpty {
                    Section("Errata du sujet") {
                        ForEach(errata) { e in
                            VStack(alignment: .leading, spacing: 6) {
                                Ligne(titre: SurveillanceExamens.titreErratum(e), detail: e.texte)
                                if e.lu {
                                    Text("Lu").font(Academie.police(.footnote)).foregroundStyle(.secondary)
                                } else {
                                    Button("J'ai lu, à annoncer en salle") {
                                        agir { try await modele.cles.executer(SurveillanceExamens.intentionErratumLu(e.id)) { k in try await modele.client!.accuserErratum(e.id, cle: k) } }
                                    }
                                    .buttonStyle(.bordered)
                                    .disabled(enCours)
                                }
                            }
                        }
                    }
                }
            }
            Section("Candidats") {
                Chargeur(modele: modele, cle: "appel-examen-\(surveillance.salleEpreuveId)#\(rechargement)", charger: {
                    direct(SurveillanceExamens.ordonnerAppel(try await modele.client!.appelSalleExamen(surveillance.salleEpreuveId)))
                }) { lignes, _ in
                    Text(SurveillanceExamens.resume(lignes)).font(Academie.police(.footnote))
                    if lignes.isEmpty { Text("Aucun candidat dans cette salle.") }
                    ForEach(lignes) { c in
                        VStack(alignment: .leading, spacing: 6) {
                            Ligne(titre: "Table \(c.numeroTable) · \(SurveillanceExamens.nomComplet(c))",
                                  detail: SurveillanceExamens.libelleStatut(c.statut) + (c.sortieLe != nil ? " · sorti" : ""))
                            if c.retardHorsDelai {
                                Text("Arrivé après le retard admis : prévenez la direction.").accessibilityIdentifier("exa-hors-delai-\(c.candidatId)")
                            }
                            if !c.mesures.isEmpty {
                                Text("Mesures : " + c.mesures.map(SurveillanceExamens.libelleMesure).joined(separator: ", "))
                                    .font(Academie.police(.footnote)).foregroundStyle(.secondary)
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
            Section("Interruption de l'épreuve") {
                TextField("Minutes à rendre", text: $minutesRendues).keyboardType(.numberPad)
                TextField("Motif", text: $motifInterruption)
                Button("Rendre le temps perdu") {
                    guard let corps = SurveillanceExamens.corpsTemps(minutes: minutesRendues, motif: motifInterruption) else { return }
                    agir {
                        try await modele.cles.executer(SurveillanceExamens.intentionTemps(surveillance.salleEpreuveId, corps)) { k in try await modele.client!.rendreTempsExamen(surveillance.salleEpreuveId, corps, cle: k) }
                        minutesRendues = ""
                        motifInterruption = ""
                    }
                }
                .disabled(enCours || SurveillanceExamens.corpsTemps(minutes: minutesRendues, motif: motifInterruption) == nil)
            }
            Section("Signaler un incident") {
                if incidentSignale { Text("Incident signalé à l'organisation.").font(Academie.police(.footnote)) }
                Picker("Nature", selection: $natureIncident) {
                    ForEach(SurveillanceExamens.naturesIncident) { Text($0.libelle).tag($0.code) }
                }
                TextField("Ce qui s'est passé", text: $descriptionIncident, axis: .vertical)
                if let e = SurveillanceExamens.erreurIncident(descriptionIncident), !descriptionIncident.isEmpty {
                    Text(e).font(Academie.police(.footnote)).foregroundStyle(.red)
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
