#if os(iOS)
import ScolIACore
import SwiftUI

private func lue<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranConseilsSeance = EcranDeclare(.conseilsSeance) { EcranConseilsSeance(modele: $0.modele) }

/// Conseil de classe (socle 23) : mes conseils, avis pendant la préparation, puis la séance (émargement, appréciation et
/// mentions, clôture). Planification et procès-verbal : web. Le serveur juge chaque geste.
struct EcranConseilsSeance: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "conseils-seance", charger: {
                lue(try await modele.client!.conseilsDeClasse())
            }) { liste, _ in
                if liste.isEmpty { Text("Aucun conseil de classe ne vous concerne.") }
                ForEach(liste) { c in
                    NavigationLink {
                        FicheConseilSeance(modele: modele, id: c.id)
                    } label: {
                        Ligne(titre: "\(c.classe) · \(c.periode)",
                              detail: [c.debutLocal, c.salle].compactMap { $0 }.joined(separator: " · "),
                              droite: ConseilsSeance.libelleEtat(c.etat))
                    }
                }
            }
        }
        .navigationTitle("Conseil de classe")
    }
}

private struct SeanceLue {
    let fiche: FicheConseil
    let avis: [AvisConseil]
    let examens: [ExamenConseil]
}

private struct FicheConseilSeance: View {
    let modele: AppModele
    let id: String
    @State private var version = 0
    @State private var envoi = false
    @State private var erreur: String?
    @State private var confirmerCloture = false

    var body: some View {
        List {
            if let e = erreur { MessageErreur(texte: e) }
            Chargeur(modele: modele, cle: "conseil-\(id)-\(version)", charger: { lue(try await lire()) }) { s, _ in
                contenu(s)
            }
        }
        .navigationTitle("Conseil")
    }

    /// Avis et examens : refusés à qui n'est pas concerné, la fiche reste lisible.
    private func lire() async throws -> SeanceLue {
        let client = modele.client!
        let fiche = try await client.ficheConseil(id)
        var avis: [AvisConseil] = []
        do { avis = try await client.avisDuConseil(id) } catch ErreurApi.interdit {}
        var examens: [ExamenConseil] = []
        if ["en_seance", "tenu", "clos"].contains(fiche.conseil.etat) {
            do { examens = try await client.examensConseil(id) } catch ErreurApi.interdit {}
        }
        return SeanceLue(fiche: fiche, avis: avis, examens: examens)
    }

    /// Un geste, une clé d'idempotence par intention ; l'échec est dit à l'écran.
    private func geste(_ intention: String, _ action: @escaping (String) async throws -> Void) {
        envoi = true
        erreur = nil
        Task {
            do {
                try await modele.cles.executer(intention) { try await action($0) }
                version += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.horsLigne {
                erreur = "Pas de réseau : rien n'est parti. Réessayez, ce ne sera pas envoyé deux fois."
            } catch {
                erreur = error.localizedDescription
            }
            envoi = false
        }
    }

    @ViewBuilder
    private func contenu(_ s: SeanceLue) -> some View {
        let fiche = s.fiche
        let client = modele.client!
        Section {
            Ligne(titre: "\(fiche.conseil.classe) · \(fiche.conseil.periode)",
                  detail: "\(fiche.conseil.debutLocal) · Présidence : \(fiche.conseil.president)",
                  droite: ConseilsSeance.libelleEtat(fiche.conseil.etat))
            if ConseilsSeance.peutOuvrirSeance(fiche) {
                Button("Ouvrir la séance") {
                    geste("conseil-ouvrir:\(id)") { try await client.ouvrirSeanceConseil(id, cle: $0) }
                }
                .disabled(envoi)
            }
        }
        if ConseilsSeance.peutEmarger(fiche) {
            Section("Présents") {
                // Une même personne peut avoir deux rôles (PP et secrétaire) : une seule ligne d'émargement.
                ForEach(fiche.participants.enumerated().filter { i, p in fiche.participants.firstIndex { $0.userId == p.userId } == i }.map(\.element), id: \.userId) { p in
                    Picker(p.nom, selection: Binding(
                        get: { p.presence },
                        set: { code in
                            geste("conseil-presence:\(id):\(p.userId):\(code)") {
                                try await client.emargerConseil(id, EmargementConseilBody(userId: p.userId, presence: code), cle: $0)
                            }
                        })) {
                        if !ConseilsSeance.presences.contains(where: { $0.code == p.presence }) { Text("Convoqué").tag(p.presence) }
                        ForEach(ConseilsSeance.presences, id: \.code) { Text($0.libelle).tag($0.code) }
                    }
                    .disabled(envoi)
                    // BUL-464 : le rappel de confidentialité des délégués est noté une fois.
                    if p.role.hasPrefix("delegue_") {
                        if p.confidentialiteAcceptee == true {
                            Text("Confidentialité acceptée").font(.footnote)
                        } else {
                            Button("Confidentialité rappelée et acceptée") {
                                geste("conseil-confidentialite:\(id):\(p.userId)") {
                                    try await client.emargerConseil(id, EmargementConseilBody(userId: p.userId, presence: p.presence, confidentialite: true), cle: $0)
                                }
                            }
                            .disabled(envoi || !ConseilsSeance.presences.contains { $0.code == p.presence })
                        }
                    }
                }
            }
        }
        Section("Élèves (\(fiche.eleves.count))") {
            ForEach(fiche.eleves) { e in
                NavigationLink {
                    EleveDuConseil(
                        fiche: fiche, eleve: e, avis: s.avis.filter { $0.eleveId == e.eleveId },
                        examen: s.examens.first { $0.eleveId == e.eleveId },
                        deposer: { texte in
                            let corps = AvisConseilBody(eleveId: e.eleveId, nature: "avis", texte: texte)
                            geste("conseil-avis:\(id):\(e.eleveId):\(texte.hashValue)") { try await client.deposerAvisConseil(id, corps, cle: $0) }
                        },
                        arreter: { corps in
                            geste("conseil-arret:\(id):\(e.eleveId):\(corps.appreciationConseil ?? ""):\(corps.mentionTypeIds.joined(separator: ","))") {
                                try await client.arreterExamenConseil(id, corps, cle: $0)
                            }
                        })
                } label: {
                    Ligne(titre: e.nom, detail: ConseilsSeance.resumeEleve(e),
                          droite: s.examens.contains { $0.eleveId == e.eleveId && $0.etat == "arrete" } ? "Arrêté" : nil)
                }
            }
        }
        if ConseilsSeance.peutArreter(fiche) {
            let restants = ConseilsSeance.restants(fiche, s.examens)
            Section {
                if !restants.isEmpty {
                    Button("Arrêter les \(restants.count) autres sans remarque") {
                        geste("conseil-lot:\(id):\(restants.count)") { try await client.arreterEnLotConseil(id, restants, cle: $0) }
                    }
                    .disabled(envoi)
                } else {
                    Button("Clore la séance") { confirmerCloture = true }
                        .disabled(envoi)
                        .confirmationDialog("Clore la séance ?", isPresented: $confirmerCloture, titleVisibility: .visible) {
                            Button("Confirmer la clôture") {
                                geste("conseil-cloturer:\(id)") { try await client.cloturerSeanceConseil(id, cle: $0) }
                            }
                        } message: {
                            Text("Après la clôture, les examens ne se modifient plus et les bulletins les reprennent.")
                        }
                }
            }
        }
    }
}

private struct EleveDuConseil: View {
    let fiche: FicheConseil
    let eleve: EleveSeanceConseil
    let avis: [AvisConseil]
    let examen: ExamenConseil?
    let deposer: (String) -> Void
    let arreter: (ArretExamenBody) -> Void
    @Environment(\.dismiss) private var fermer
    @State private var monAvis = ""
    @State private var appreciation = ""
    @State private var mentions: Set<String> = []
    @State private var motif = ""

    var body: some View {
        Form {
            Section {
                Text(ConseilsSeance.resumeEleve(eleve))
                ForEach(Array(avis.enumerated()), id: \.offset) { Text(($0.element.nature == "note_president" ? "Note au président : " : "") + "« \($0.element.texte) »") }
            }
            if ConseilsSeance.peutDeposerAvis(fiche) {
                Section("Mon avis") {
                    TextField("Mon avis", text: $monAvis, axis: .vertical)
                    Button("Déposer mon avis") {
                        deposer(monAvis.trimmingCharacters(in: .whitespacesAndNewlines))
                        fermer()
                    }
                    .disabled(!ConseilsSeance.avisValide(monAvis))
                }
            }
            if ConseilsSeance.peutArreter(fiche) {
                Section("Appréciation du conseil") {
                    TextField("Appréciation", text: $appreciation, axis: .vertical)
                    ForEach(fiche.mentions.filter { !$0.archivee }) { m in
                        Toggle(m.libelle, isOn: Binding(
                            get: { mentions.contains(m.id) },
                            set: { if $0 { mentions.insert(m.id) } else { mentions.remove(m.id) } }))
                    }
                    if dejaArrete { TextField("Motif de la modification (obligatoire)", text: $motif) }
                    Button(dejaArrete ? "Modifier" : "Arrêter") {
                        arreter(ConseilsSeance.corpsArret(eleve.eleveId, appreciation: appreciation, mentions: mentions, ancien: examen, motif: motif))
                        fermer()
                    }
                    .disabled(dejaArrete && motif.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
            }
        }
        .navigationTitle(eleve.nom)
        .onAppear {
            appreciation = examen?.appreciationConseil ?? ""
            mentions = Set(examen?.mentionTypeIds ?? [])
        }
    }

    private var dejaArrete: Bool { examen?.etat == "arrete" }
}
#endif
