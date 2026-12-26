#if os(iOS)
import ScolIACore
import SwiftUI

/// Les fiches de dialogue : liste, puis une fiche ouverte à la place.
struct SectionFichesDialogue: View {
    let modele: AppModele
    @State private var ouverte: String?
    @State private var version = 0

    var body: some View {
        if let id = ouverte {
            Section {
                Button("Retour aux fiches") { ouverte = nil; version += 1 }
            }
            Chargeur(modele: modele, cle: "fiche-dialogue-\(id)-\(version)", charger: {
                Lecture(valeur: try await modele.client!.ficheDialogue(id), horsLigne: false, horodatage: Date())
            }) { fiche, _ in
                VueFicheDialogue(modele: modele, fiche: fiche) { version += 1 }
            }
        } else {
            Section("Fiches de dialogue") {
                Chargeur(modele: modele, cle: "fiches-dialogue-\(version)", charger: {
                    let liste: [MaFicheDialogue]
                    do { liste = try await modele.client!.mesFichesDialogue() }
                    catch ErreurApi.interdit { liste = [] }
                    catch ErreurApi.introuvable { liste = [] }
                    return Lecture(valeur: liste, horsLigne: false, horodatage: Date())
                }) { liste, _ in
                    if liste.isEmpty { Text("Aucune fiche de dialogue pour le moment.") }
                    ForEach(liste) { f in
                        Button { ouverte = f.id } label: {
                            Ligne(titre: "\(f.elevePrenom) · \(f.campagne)", detail: f.prochaineAction,
                                  droite: f.aFaire ? "À faire" : FichesDialogue.statut(f.statut))
                        }
                    }
                }
            }
        }
    }
}

private struct VueFicheDialogue: View {
    let modele: AppModele
    let fiche: FicheDialogue
    let apres: () -> Void
    @State private var envoi = false
    @State private var erreur: String?
    @State private var motifDesaccord = ""
    @State private var motifRefus = ""
    @State private var confirmeRefus = false
    @State private var avisEleve = ""

    var body: some View {
        Section("\(fiche.eleveNom) · \(fiche.campagne)") {
            Text(FichesDialogue.statut(fiche.statut)).font(Academie.police(.headline))
            Text(fiche.prochaineAction)
            if let erreur { MessageErreur(texte: erreur) }
        }
        if let etape = fiche.actions.deposer {
            SaisieDialogue(modele: modele, fiche: fiche, etape: etape, envoi: envoi, lancer: lancer)
        }
        ForEach(fiche.depots.reversed()) { d in
            Section("\(FichesDialogue.etape(d.etape)) : signé par \(d.signataire) le \(dateFr(d.deposeLe))") {
                ForEach(d.voeux, id: \.rang) { v in
                    Ligne(titre: "\(v.rang). \(v.destination)",
                          detail: ([v.etablissementSouhaite].compactMap { $0 } + v.reponses).joined(separator: " — "))
                }
                if let c = d.commentaire { Text("Commentaire : \(c)") }
            }
        }
        if fiche.actions.confirmer {
            Section("L'autre responsable a déposé ces vœux") {
                TextField("Motif en cas de désaccord", text: $motifDesaccord, axis: .vertical)
                Button("Je confirme") {
                    lancer("fiche-accord:\(fiche.id):oui") { c, k in try await c.confirmerVoeuxDialogue(fiche.id, accord: true, motif: nil, cle: k) }
                }.disabled(envoi)
                Button("Je ne suis pas d'accord", role: .destructive) {
                    let m = motifDesaccord
                    lancer("fiche-accord:\(fiche.id):non:\(m)") { c, k in try await c.confirmerVoeuxDialogue(fiche.id, accord: false, motif: m.isEmpty ? nil : m, cle: k) }
                }.disabled(envoi)
            }
        }
        if fiche.actions.avisEleve {
            Section("Ce que tu souhaites, toi (facultatif)") {
                TextField("Mon avis", text: $avisEleve, axis: .vertical)
                    .onAppear { if avisEleve.isEmpty { avisEleve = fiche.avisEleve ?? "" } }
                Button("Enregistrer mon avis") {
                    let t = avisEleve
                    lancer("fiche-avis:\(fiche.id):\(t)") { c, k in try await c.avisEleveDialogue(fiche.id, texte: t, cle: k) }
                }.disabled(envoi)
            }
        } else if let a = fiche.avisEleve {
            Section("Avis de l'élève") { Text(a) }
        }
        if !fiche.avis.isEmpty {
            Section("Avis du conseil de classe") {
                ForEach(Array(fiche.avis.enumerated()), id: \.offset) { _, a in
                    Ligne(titre: a.destination,
                          detail: [a.moment == "provisoire" ? "Avis provisoire" : "Proposition", a.options, a.motif].compactMap { $0 }.joined(separator: " — "),
                          droite: FichesDialogue.avis(a.avis))
                }
            }
        }
        if let d = fiche.decision { decision(d) }
        if let a = fiche.appel { appel(a) }
    }

    @ViewBuilder private func decision(_ d: DecisionDialogue) -> some View {
        Section("Décision d'orientation") {
            Text(d.destination).font(Academie.police(.headline))
            if let m = d.motivation { Text("Motivation : \(m)") }
            Text("Réponse attendue avant le \(dateFr(d.limiteReponse)).")
            if let r = d.reponse {
                Text(r == "accepte" ? "Décision acceptée." : r == "refuse" ? "Décision refusée." : "Décision définitive : la direction a constaté l'absence de réponse.")
            }
            if fiche.actions.repondreDecision {
                Button("J'accepte la décision") {
                    lancer("fiche-decision:\(fiche.id):oui") { c, k in let p = try await preuve(c, "accepter")
                        try await c.repondreDecisionDialogue(fiche.id, accepte: true, motif: nil, cle: k, preuve: p)
                    }
                }.disabled(envoi)
                Button("Je refuse et je fais appel", role: .destructive) { confirmeRefus.toggle() }.disabled(envoi)
                if confirmeRefus {
                    Text("Refuser ouvre un appel devant la commission.")
                    TextField("Motif du refus", text: $motifRefus, axis: .vertical)
                    Button("Confirmer mon refus") {
                        let m = motifRefus
                        lancer("fiche-decision:\(fiche.id):non:\(m)") { c, k in let p = try await preuve(c, "contester")
                            try await c.repondreDecisionDialogue(fiche.id, accepte: false, motif: m, cle: k, preuve: p)
                        }
                    }.disabled(envoi || motifRefus.trimmingCharacters(in: .whitespaces).isEmpty)
                }
            }
        }
    }

    @ViewBuilder private func appel(_ a: AppelDialogue) -> some View {
        Section("Appel : \(FichesDialogue.appel(a.etat))") {
            Text(fiche.procedureAppel)
            if let c = a.commission { Text("Commission : \(c)" + (a.commissionLe.map { " le \(dateFr($0))" } ?? "")) }
            if let i = a.issue { Text(i == "reformee" ? "Issue : décision réformée (\(a.destination ?? ""))" : "Issue : décision maintenue") }
            if let o = a.observations { Text("Observations : \(o)") }
            if fiche.actions.retirerAppel {
                Button("Retirer mon appel") {
                    lancer("fiche-appel-retrait:\(fiche.id)") { c, k in let p = try await preuve(c, "retirer")
                        try await c.retirerAppelDialogue(fiche.id, cle: k, preuve: p)
                    }
                }.disabled(envoi)
            }
        }
    }

    /// La passkey est redemandée à chaque geste sur une décision, quand la campagne l'exige.
    private func preuve(_ client: ApiClient, _ geste: String) async throws -> PreuveDialogue? {
        guard fiche.actions.preuvePasskey == true else { return nil }
        return try await client.preuveDialogue(fiche.id, geste: geste, passkey: PasskeyApple(), rpId: LecteurRattachement.domaineScolia)
    }

    /// Une écriture à la fois, erreur dite, clé d'idempotence par intention.
    private func lancer(_ intention: String, _ action: @escaping (ApiClient, String) async throws -> Void) {
        if envoi { return }
        envoi = true
        erreur = nil
        Task { @MainActor in
            defer { envoi = false }
            do {
                let client = modele.client!
                _ = try await modele.cles.executer(intention) { (k: String) async throws -> Bool in
                    try await action(client, k)
                    return true
                }
                apres()
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.horsLigne {
                erreur = "Pas de réseau : rien n'est parti. Réessayez, l'envoi ne sera pas fait deux fois."
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

private struct SaisieDialogue: View {
    let modele: AppModele
    let fiche: FicheDialogue
    let etape: String
    let envoi: Bool
    let lancer: (String, @escaping (ApiClient, String) async throws -> Void) -> Void
    @State private var voeux: [String] = []
    @State private var coches: Set<String> = []
    @State private var textes: [String: String] = [:]
    @State private var commentaire = ""

    private var nombre: Int { min(fiche.destinations.count, FichesDialogue.voeuxMax) }
    private func voeu(_ i: Int) -> Binding<String> {
        Binding(get: { i < voeux.count ? voeux[i] : "" }, set: { if i < voeux.count { voeux[i] = $0 } })
    }
    private func texte(_ cle: String) -> Binding<String> {
        Binding(get: { textes[cle] ?? "" }, set: { textes[cle] = $0 })
    }
    private func coche(_ cle: String) -> Binding<Bool> {
        Binding(get: { coches.contains(cle) }, set: { if $0 { coches.insert(cle) } else { coches.remove(cle) } })
    }

    var body: some View {
        Section(FichesDialogue.etape(etape)) {
            Text("Classez vos vœux, du préféré au moins préféré. Un nouvel envoi remplace le précédent.")
                .onAppear {
                    if voeux.isEmpty {
                        let avant = fiche.depots.last?.voeux ?? []
                        voeux = (0..<nombre).map { $0 < avant.count ? avant[$0].destinationId : "" }
                    }
                }
            ForEach(0..<nombre, id: \.self) { i in
                Picker("Vœu \(i + 1)", selection: voeu(i)) {
                    Text("— choisir —").tag("")
                    ForEach(fiche.destinations) { Text($0.libelle).tag($0.id) }
                }
                if !voeu(i).wrappedValue.isEmpty {
                    ForEach(FichesDialogue.questionsPour(fiche.questions, destination: voeu(i).wrappedValue)) { q in
                        if q.nature == "texte" {
                            TextField(q.libelle, text: texte("\(i):\(q.id)"), axis: .vertical)
                        } else {
                            Text("\(q.libelle) (\(q.minChoix) à \(q.maxChoix))")
                            ForEach(q.choix) { c in Toggle(c.libelle, isOn: coche("\(i):\(c.id)")) }
                        }
                    }
                }
            }
            TextField("Commentaire (facultatif)", text: $commentaire, axis: .vertical)
            Text("L'envoi est signé avec l'identité de votre compte.")
            Button("Signer et envoyer") { envoyer() }
                .disabled(envoi || !FichesDialogue.saisieValide(voeux))
        }
    }

    private func envoyer() {
        let liste: [VoeuDialogueBody] = voeux.enumerated().filter { !$0.element.isEmpty }.map { i, destination in
            let reponses: [ReponseQuestionDialogueBody] = FichesDialogue.questionsPour(fiche.questions, destination: destination).compactMap { q in
                let choisis = q.choix.filter { coches.contains("\(i):\($0.id)") }.map(\.id)
                let t = (textes["\(i):\(q.id)"] ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
                if choisis.isEmpty && t.isEmpty { return nil }
                return ReponseQuestionDialogueBody(questionId: q.id, choix: choisis, texte: t.isEmpty ? nil : t)
            }
            return VoeuDialogueBody(destinationId: destination, reponses: reponses)
        }
        let c = commentaire.trimmingCharacters(in: .whitespacesAndNewlines)
        let corps = DepotDialogueBody(etape: etape, voeux: liste, commentaire: c.isEmpty ? nil : c,
                                      signature: "")
        let intention = "fiche-voeux:\(fiche.id):\(voeux.joined(separator: ",")):\(coches.sorted().joined()):\(textes.values.sorted().joined()):\(c)"
        lancer(intention) { client, k in try await client.deposerVoeuxDialogue(fiche.id, corps, cle: k) }
    }
}
#endif
