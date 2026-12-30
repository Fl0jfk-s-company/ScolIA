#if os(iOS)
import ScolIACore
import SwiftUI

let ecranAssistantIa = EcranDeclare(.assistantIa) { EcranAssistantIa(modele: $0.modele) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Une écriture : une intention, une clé d'idempotence ; le refus du serveur est lu tel quel (message d'erreur renvoyé).
@MainActor
func ecrire<T>(_ modele: AppModele, _ intention: String, _ appel: @escaping (String) async throws -> T) async -> (T?, String?) {
    do {
        let r = try await modele.cles.executer(intention) { k in try await appel(k) }
        return (r, nil)
    } catch ErreurApi.nonAuthentifie {
        modele.sessionPerdue()
        return (nil, nil)
    } catch ErreurApi.appliTropAncienne(let m) {
        modele.miseAJourRequise = m
        return (nil, m)
    } catch is CancellationError {
        return (nil, nil)
    } catch {
        return (nil, error.localizedDescription)
    }
}

/// Assistant IA (socle 30, CH9b), miroir de `AssistantIa.kt` : reformuler un texte, poser une question aux documents de
/// l'établissement, préparer la réponse à un fil, relire ses conversations, carte de confirmation d'un brouillon. La mention
/// « assistant automatique » reste affichée ; le texte du modèle est rendu en texte ; rien n'est gardé sur l'appareil ;
/// l'assistant ne confirme jamais à la place de la personne et le serveur re-vérifie.
struct EcranAssistantIa: View {
    let modele: AppModele
    @State private var vue = "accueil"
    /// Enchaînement d'où la carte a été ouverte : on y revient après elle.
    @State private var plan: String?

    var body: some View {
        List {
            Section {
                // Mention permanente (art. 50 du règlement européen sur l'IA) : jamais masquée.
                Text(AssistantIa.mentionParDefaut).font(Academie.police(.footnote)).accessibilityIdentifier("ia-mention")
                if vue != "accueil" {
                    Button("Retour à l'assistant") { vue = "accueil"; plan = nil }.frame(minHeight: 44).accessibilityIdentifier("ia-retour")
                }
            }
            switch vue {
            case "reformuler": ReformulerVue(modele: modele)
            case "question": QuestionVue(modele: modele)
            case "message": PreparerMessageVue(modele: modele) { vue = "brouillon:\($0)" }
            case "conversations": ConversationsVue(modele: modele)
            case "metiers": MetiersVue(modele: modele)
            case "suite": PlansAssistantVue(modele: modele) { plan = $0; vue = "plan:\($0)" }
            case let v where v.hasPrefix("plan:"): PlanAssistantVue(modele: modele, id: String(v.dropFirst("plan:".count))) { vue = "brouillon:\($0)" }
            case let v where v.hasPrefix("brouillon:"): BrouillonVue(modele: modele, id: String(v.dropFirst("brouillon:".count))) { vue = plan.map { "plan:\($0)" } ?? "accueil" }
            case "absence": AbsenceVue(modele: modele) { vue = "brouillon:\($0)" }
            default: AccueilVue(modele: modele) { vue = $0 }
            }
        }
        .navigationTitle("Assistant")
    }
}

private struct AccueilVue: View {
    let modele: AppModele
    let aller: (String) -> Void

    var body: some View {
        Chargeur(modele: modele, cle: "ia-etat", charger: { direct(try await modele.client!.etatIa()) }) { e, _ in
            Section {
                Text(AssistantIa.resumeEtat(e)).accessibilityIdentifier("ia-resume")
                Chargeur(modele: modele, cle: "ia-quota", charger: { direct(try await modele.client!.consommationIa()) }) { c, _ in
                    Text(AssistantIa.libelleQuota(c)).font(Academie.police(.footnote)).accessibilityIdentifier("ia-quota")
                }
            }
            Section {
                if AssistantIa.tacheOuverte(e, AssistantIa.tacheReformuler) { entree("Reformuler un texte", "ia-aller-reformuler", "reformuler") }
                if AssistantIa.tacheOuverte(e, AssistantIa.tacheQuestion) { entree("Poser une question aux documents", "ia-aller-question", "question") }
                if AssistantIa.tacheOuverte(e, AssistantIa.tacheMessage) { entree("Préparer une réponse à un message", "ia-aller-message", "message") }
                Chargeur(modele: modele, cle: "ia-droits", charger: { direct(try await modele.client!.mesDroits()) }) { d, _ in
                    if AbsenceAnnoncee.ouverte(d) { entree("Enregistrer une absence annoncée", "ia-aller-absence", "absence") }
                }
                entree("L'assistant par domaine", "ia-aller-metiers", "metiers")
                entree(PlansIa.titre, "ia-aller-suite", "suite")
                entree("Mes conversations", "ia-aller-conversations", "conversations")
            }
        }
    }

    private func entree(_ libelle: String, _ id: String, _ cible: String) -> some View {
        Button(libelle) { aller(cible) }.frame(minHeight: 44).accessibilityIdentifier(id)
    }
}

private struct MetiersVue: View {
    let modele: AppModele
    @State private var choisi: MetierIa?

    var body: some View {
        if let m = choisi {
            Section {
                Button("Toutes les fonctions") { choisi = nil }.frame(minHeight: 44).accessibilityIdentifier("ia-metiers-retour")
            }
            FormulaireMetierVue(modele: modele, metier: m).id(m.code)
        } else {
            Chargeur(modele: modele, cle: "ia-metiers", charger: { direct(try await modele.client!.metiersIa()) }) { l, _ in
                if l.isEmpty { Text("Aucune fonction ne vous est ouverte.") }
                ForEach(AssistantMetiers.parDomaine(l), id: \.domaine) { g in
                    Section(g.domaine) {
                        ForEach(g.fonctions) { f in
                            Button(f.libelle) { choisi = f }.frame(minHeight: 44).accessibilityIdentifier("ia-metier-\(f.code)")
                        }
                    }
                }
            }
        }
    }
}

private struct FormulaireMetierVue: View {
    let modele: AppModele
    let metier: MetierIa
    @State private var recherche = ""
    @State private var cible: String?
    @State private var saisie = ""
    @State private var reponse: ReponseTacheIa?
    @State private var erreur: String?
    @State private var envoi = false

    var body: some View {
        let demande = AssistantMetiers.demande(metier, cible: cible, texte: saisie)
        Section(metier.libelle) {
            Text(metier.description).font(Academie.police(.footnote))
            if metier.cible == "eleve" {
                TextField("Nom de l'élève", text: $recherche)
                    .accessibilityIdentifier("ia-metier-recherche")
                    .onChange(of: recherche) { _, _ in cible = nil; reponse = nil }
            }
            if AssistantMetiers.chercheChoix(metier, recherche: recherche) {
                let q = recherche.trimmingCharacters(in: .whitespaces)
                Chargeur(modele: modele, cle: "ia-choix-\(metier.code)-\(q)", charger: { direct(try await modele.client!.choixMetierIa(metier.code, recherche: q)) }) { l, _ in
                    if l.isEmpty { Text("Aucun résultat.") }
                    ForEach(l) { c in
                        Button(cible == c.id ? "✓ \(c.libelle)" : c.libelle) { cible = c.id; reponse = nil }
                            .frame(minHeight: 44).accessibilityIdentifier("ia-choix-\(c.id)")
                    }
                }
            }
            if let libelle = metier.saisie {
                Text(libelle).font(Academie.police(.footnote))
                TextEditor(text: $saisie)
                    .frame(minHeight: 120)
                    .accessibilityIdentifier("ia-metier-texte")
                    .onChange(of: saisie) { _, v in
                        if v.count > AssistantIa.texteMax { saisie = String(v.prefix(AssistantIa.texteMax)) }
                        reponse = nil
                    }
                Text(AssistantIa.compteur(saisie)).font(Academie.police(.footnote))
            }
            Button("Lancer") {
                guard let demande else { return }
                envoi = true; erreur = nil
                Task {
                    let (r, e) = await ecrire(modele, "ia-metier:\(metier.code):\(demande.hashValue)") { k in try await modele.client!.lancerMetierIa(metier.code, demande, cle: k) }
                    reponse = r; erreur = e; envoi = false
                }
            }
            .disabled(demande == nil || envoi).frame(minHeight: 44).accessibilityIdentifier("ia-metier-lancer")
            if let erreur { Text(erreur).foregroundStyle(.red).accessibilityIdentifier("ia-erreur") }
        }
        if let r = reponse {
            Section {
                Text(verbatim: r.texte).accessibilityIdentifier("ia-reponse")
                Text("\(AssistantIa.libelleMode(r)). \(AssistantIa.mention(r.mention))").font(Academie.police(.footnote))
            }
        }
    }
}

private struct ReformulerVue: View {
    let modele: AppModele
    @State private var saisie = ""
    @State private var reponse: ReponseTacheIa?
    @State private var erreur: String?
    @State private var envoi = false

    var body: some View {
        let texte = AssistantIa.texteValide(saisie)
        Section("Reformuler un texte") {
            Text("N'écrivez aucune donnée d'élève : le texte est confié tel quel à l'assistant.").font(Academie.police(.footnote))
            TextEditor(text: $saisie)
                .frame(minHeight: 120)
                .accessibilityIdentifier("ia-reformuler-texte")
                .onChange(of: saisie) { _, v in
                    if v.count > AssistantIa.texteMax { saisie = String(v.prefix(AssistantIa.texteMax)) }
                    reponse = nil
                }
            BoutonDictee(saisie: $saisie, max: AssistantIa.texteMax)
            Text(AssistantIa.compteur(saisie)).font(Academie.police(.footnote))
            Button("Reformuler") {
                guard let texte else { return }
                envoi = true; erreur = nil
                Task {
                    let (r, e) = await ecrire(modele, "ia-reformule:\(texte.hashValue)") { k in try await modele.client!.lancerTacheIa(AssistantIa.tacheReformuler, texte: texte, cle: k) }
                    reponse = r; erreur = e; envoi = false
                }
            }
            .disabled(texte == nil || envoi).frame(minHeight: 44).accessibilityIdentifier("ia-reformuler-envoyer")
            if let erreur { Text(erreur).foregroundStyle(.red).accessibilityIdentifier("ia-erreur") }
        }
        if let r = reponse {
            Section {
                // Rendu en texte, jamais en HTML ni en Markdown interprété.
                Text(verbatim: r.texte).accessibilityIdentifier("ia-reponse")
                Text("\(AssistantIa.libelleMode(r)). \(AssistantIa.mention(r.mention))").font(Academie.police(.footnote))
            }
        }
    }
}

private struct QuestionVue: View {
    let modele: AppModele
    @State private var saisie = ""
    @State private var reponse: ReponseDocumentIa?
    @State private var erreur: String?
    @State private var envoi = false

    var body: some View {
        let texte = AssistantIa.texteValide(saisie)
        Section("Une question aux documents") {
            Text("Réponse à partir des documents validés de l'établissement, avec leurs sources.").font(Academie.police(.footnote))
            TextField("Votre question", text: $saisie, axis: .vertical)
                .lineLimit(2...6)
                .frame(minHeight: 44)
                .accessibilityIdentifier("ia-question-texte")
                .onChange(of: saisie) { _, v in
                    if v.count > AssistantIa.texteMax { saisie = String(v.prefix(AssistantIa.texteMax)) }
                    reponse = nil
                }
            BoutonDictee(saisie: $saisie, max: AssistantIa.texteMax)
            Button("Chercher") {
                guard let texte else { return }
                envoi = true; erreur = nil
                Task {
                    let (r, e) = await ecrire(modele, "ia-question:\(texte.hashValue)") { k in try await modele.client!.questionDocumentIa(texte, cle: k) }
                    reponse = r; erreur = e; envoi = false
                }
            }
            .disabled(texte == nil || envoi).frame(minHeight: 44).accessibilityIdentifier("ia-question-envoyer")
            if let erreur { Text(erreur).foregroundStyle(.red).accessibilityIdentifier("ia-erreur") }
        }
        if let r = reponse {
            Section {
                Text(verbatim: AssistantIa.resumeQuestion(r)).accessibilityIdentifier("ia-reponse")
                ForEach(r.sources) { s in
                    Ligne(titre: s.titre, detail: s.extrait.isEmpty ? nil : s.extrait).accessibilityIdentifier("ia-source-\(s.id)")
                }
                Text(AssistantIa.mention(r.mention)).font(Academie.police(.footnote))
            }
        }
    }
}

private struct PreparerMessageVue: View {
    let modele: AppModele
    let ouvrirCarte: (String) -> Void
    @State private var filChoisi: String?
    @State private var consigne = ""
    @State private var erreur: String?
    @State private var envoi = false

    var body: some View {
        let texte = AssistantIa.texteValide(consigne)
        Section("Préparer une réponse") {
            Text("L'assistant rédige un brouillon : rien n'est envoyé avant que vous le confirmiez sur sa carte.").font(Academie.police(.footnote))
        }
        Chargeur(modele: modele, cle: "ia-fils", charger: { direct(Array(try await modele.client!.fils().prefix(30))) }) { l, _ in
            Section("Fil de messagerie") {
                if l.isEmpty { Text("Aucun fil de messagerie à répondre.") }
                ForEach(l) { f in
                    Button {
                        filChoisi = f.id
                    } label: {
                        Ligne(titre: f.sujet, detail: f.eleveLabel, droite: f.id == filChoisi ? "choisi" : nil)
                    }
                    .frame(minHeight: 44)
                    .accessibilityIdentifier("ia-fil-\(f.id)")
                }
            }
        }
        Section("Votre consigne") {
            TextField("Ce que vous voulez répondre", text: $consigne, axis: .vertical)
                .lineLimit(3...8)
                .frame(minHeight: 44)
                .accessibilityIdentifier("ia-message-consigne")
            BoutonDictee(saisie: $consigne, max: AssistantIa.texteMax)
            Button("Préparer le brouillon") {
                guard let texte, let fil = filChoisi else { return }
                envoi = true; erreur = nil
                Task {
                    let (r, e) = await ecrire(modele, AssistantIa.intentionMessage(fil, texte)) { k in try await modele.client!.preparerMessageIa(filId: fil, consigne: texte, cle: k) }
                    envoi = false; erreur = e
                    if let r { ouvrirCarte(r.brouillonId) }
                }
            }
            .disabled(texte == nil || filChoisi == nil || envoi).frame(minHeight: 44).accessibilityIdentifier("ia-message-envoyer")
            if let erreur { Text(erreur).foregroundStyle(.red).accessibilityIdentifier("ia-erreur") }
        }
    }
}

struct AbsenceVue: View {
    let modele: AppModele
    var etape: (String, Int)? = nil
    let ouvrirCarte: (String) -> Void
    @State private var phrase = ""
    @State private var lu: PropositionAbsenceIa?
    @State private var erreur: String?
    @State private var envoi = false

    var body: some View {
        Section("Absence annoncée") {
            Text("Recopiez ou dictez ce que la famille vient de dire. La phrase n'est envoyée à aucun modèle et rien n'est enregistré avant votre confirmation.").font(Academie.police(.footnote))
            TextField("Par exemple : Léo sera absent demain matin", text: $phrase, axis: .vertical)
                .lineLimit(3...8).frame(minHeight: 44).accessibilityIdentifier("ia-absence-phrase")
                .onChange(of: phrase) { _, _ in lu = nil }
            Button("Lire la phrase") {
                let t = String(phrase.trimmingCharacters(in: .whitespacesAndNewlines).prefix(AbsenceAnnoncee.phraseMax))
                envoi = true; erreur = nil; lu = nil
                Task {
                    let (r, e) = await ecrire(modele, "ia-absence-lire") { _ in try await modele.client!.lireAbsenceIa(t) }
                    envoi = false; erreur = e; lu = r
                }
            }
            .disabled(phrase.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || envoi)
            .frame(minHeight: 44).accessibilityIdentifier("ia-absence-lire")
            if let erreur { Text(erreur).foregroundStyle(.red).accessibilityIdentifier("ia-erreur") }
        }
        if let p = lu {
            if let refus = p.refus {
                Text(AbsenceAnnoncee.refus(refus)).accessibilityIdentifier("ia-absence-refus")
            } else if p.eleves.isEmpty {
                Text("Aucun élève reconnu. Ajoutez son prénom et son nom à la phrase.").accessibilityIdentifier("ia-absence-aucun")
            } else {
                PropositionAbsenceVue(modele: modele, proposition: p, etape: etape, ouvrirCarte: ouvrirCarte)
            }
        }
    }
}

private struct PropositionAbsenceVue: View {
    let modele: AppModele
    let proposition: PropositionAbsenceIa
    let etape: (String, Int)?
    let ouvrirCarte: (String) -> Void
    @State private var eleve: String?
    @State private var appelant: String?
    @State private var debut = ""
    @State private var fin = ""
    @State private var moment = "journee"
    @State private var motif: String?
    @State private var erreur: String?
    @State private var envoi = false

    var body: some View {
        Section("Élève") {
            ForEach(proposition.eleves) { e in
                choix(AbsenceAnnoncee.libelleEleve(e), e.id == eleve, "ia-absence-eleve-\(e.id)") { eleve = e.id; appelant = nil }
            }
        }
        if let e = proposition.eleves.first(where: { $0.id == eleve }) {
            Section("Qui prévient ?") {
                if e.appelants.isEmpty { Text("Aucun responsable avec un compte pour cet élève : passez par l'écran des absences.") }
                ForEach(e.appelants) { a in choix(a.nom, a.id == appelant, "ia-absence-appelant-\(a.id)") { appelant = a.id } }
            }
        }
        Section("Jours (AAAA-MM-JJ)") {
            TextField("Du", text: $debut).frame(minHeight: 44).accessibilityIdentifier("ia-absence-debut")
            TextField("Au", text: $fin).frame(minHeight: 44).accessibilityIdentifier("ia-absence-fin")
        }
        Section("Durée") {
            ForEach(AbsenceAnnoncee.moments, id: \.0) { m in choix(m.1, m.0 == moment, "ia-absence-moment-\(m.0)") { moment = m.0 } }
        }
        Section("Motif") {
            ForEach(proposition.motifs, id: \.code) { m in choix(m.libelle, m.code == motif, "ia-absence-motif-\(m.code)") { motif = m.code } }
            Button("Préparer la confirmation") {
                switch AbsenceAnnoncee.demande(eleve: eleve, appelant: appelant, debut: debut, fin: fin, moment: moment, motif: motif) {
                case .manque(let message): erreur = message
                case .prete(let corps):
                    envoi = true; erreur = nil
                    let intention = "ia-absence:" + corps.parametres.map { $0.uuid ?? $0.date ?? $0.code ?? "" }.joined(separator: ":")
                    Task {
                        let (r, e) = await ecrire(modele, "\(intention):\(etape?.0 ?? ""):\(etape?.1 ?? 0)") { k in
                            if let etape { return try await modele.client!.preparerEtapeAbsenceIa(etape.0, rang: etape.1, corps: corps, cle: k) }
                            return try await modele.client!.preparerBrouillonIa(corps, cle: k).id
                        }
                        envoi = false; erreur = e
                        if let r { ouvrirCarte(r) }
                    }
                }
            }
            .disabled(envoi).frame(minHeight: 44).accessibilityIdentifier("ia-absence-preparer")
            if let erreur { Text(erreur).foregroundStyle(.red).accessibilityIdentifier("ia-absence-manque") }
        }
        .onAppear {
            if eleve == nil && !proposition.aChoisir { eleve = proposition.eleves.first?.id }
            if debut.isEmpty { debut = proposition.debut ?? "" }
            if fin.isEmpty { fin = proposition.fin ?? "" }
            moment = proposition.moment
        }
    }

    private func choix(_ libelle: String, _ choisi: Bool, _ id: String, _ choisir: @escaping () -> Void) -> some View {
        Button(choisi ? "✓ \(libelle)" : libelle, action: choisir).frame(minHeight: 44).accessibilityIdentifier(id)
    }
}

private struct BrouillonVue: View {
    let modele: AppModele
    let id: String
    let termine: () -> Void
    @State private var version = 0
    @State private var message: String?
    @State private var envoi = false

    var body: some View {
        Chargeur(modele: modele, cle: "ia-brouillon-\(id)-\(version)", charger: { direct(try await modele.client!.brouillonIa(id)) }) { b, _ in
            Section("Brouillon à confirmer") {
                Text(AssistantIa.libelleEtatBrouillon(b)).font(Academie.police(.headline)).accessibilityIdentifier("ia-brouillon-etat")
                Text(AssistantIa.libelleNiveau(b.niveau)).font(Academie.police(.footnote))
                // Aperçu rédigé par le serveur, rendu en texte.
                Text(verbatim: b.apercu).accessibilityIdentifier("ia-brouillon-apercu")
            }
            if !b.elements.isEmpty {
                Section("Éléments retenus") {
                    ForEach(b.elements.sorted { $0.rang < $1.rang }) { el in
                        Toggle(el.apercu, isOn: Binding(
                            get: { el.retenu },
                            set: { v in
                                envoi = true
                                Task {
                                    let (_, e) = await ecrire(modele, "\(AssistantIa.intentionElement(id, el.rang)):\(v)") { k in try await modele.client!.retenirElementIa(id, rang: el.rang, retenu: v, cle: k) }
                                    message = e; envoi = false; version += 1
                                }
                            }
                        ))
                        .disabled(b.etat != "propose" || envoi)
                        .frame(minHeight: 44)
                        .accessibilityIdentifier("ia-element-\(el.rang)")
                    }
                }
            }
            Section {
                if let message { Text(message).accessibilityIdentifier("ia-brouillon-message") }
                if b.etat == "propose" {
                    Button("Confirmer") {
                        envoi = true
                        Task {
                            let (r, e) = await ecrire(modele, AssistantIa.intentionConfirmation(id)) { k in try await modele.client!.confirmerBrouillonIa(id, cle: k) }
                            message = e ?? r.map(AssistantIa.messageIssue); envoi = false; version += 1
                        }
                    }
                    .disabled(!AssistantIa.confirmable(b) || envoi).frame(minHeight: 44).accessibilityIdentifier("ia-confirmer")
                    Button("Abandonner", role: .destructive) {
                        envoi = true
                        Task {
                            let (_, e) = await ecrire(modele, AssistantIa.intentionAbandon(id)) { k in try await modele.client!.abandonnerBrouillonIa(id, cle: k) }
                            envoi = false
                            if e == nil { termine() } else { message = e; version += 1 }
                        }
                    }
                    .disabled(envoi).frame(minHeight: 44).accessibilityIdentifier("ia-abandonner")
                }
                Text(AssistantIa.mention(b.mention)).font(Academie.police(.footnote))
            }
        }
    }
}

private struct ConversationsVue: View {
    let modele: AppModele
    @State private var ouverte: String?
    @State private var version = 0
    @State private var message: String?

    var body: some View {
        if let id = ouverte {
            Chargeur(modele: modele, cle: "ia-conv-\(id)", charger: { direct(try await modele.client!.conversationIa(id)) }) { c, _ in
                Section(AssistantIa.titreConversation(c.conversation)) {
                    Text(AssistantIa.detailConversation(c.conversation)).font(Academie.police(.footnote))
                    ForEach(AssistantIa.messagesTries(c.messages)) { m in
                        Ligne(titre: AssistantIa.libelleAuteur(m), detail: m.contenu).accessibilityIdentifier("ia-message-\(m.rang)")
                    }
                    Text(AssistantIa.mention(c.mention)).font(Academie.police(.footnote))
                }
                Section {
                    Button("Retour aux conversations") { ouverte = nil; version += 1 }.frame(minHeight: 44).accessibilityIdentifier("ia-conv-fermer")
                    Button("Effacer cette conversation", role: .destructive) {
                        Task {
                            let (_, e) = await ecrire(modele, AssistantIa.intentionEfface(id)) { k in try await modele.client!.effacerConversationIa(id, cle: k) }
                            message = e ?? "Conversation effacée."
                            if e == nil { ouverte = nil }
                            version += 1
                        }
                    }
                    .frame(minHeight: 44).accessibilityIdentifier("ia-conv-effacer")
                }
            }
        } else {
            Section("Mes conversations") {
                if let message { Text(message).font(Academie.police(.footnote)).accessibilityIdentifier("ia-conv-message") }
            }
            Chargeur(modele: modele, cle: "ia-convs-\(version)", charger: { direct(AssistantIa.conversationsTriees(try await modele.client!.conversationsIa())) }) { l, _ in
                Section {
                    if l.isEmpty { Text("Aucune conversation.") }
                    ForEach(l) { c in
                        Button {
                            ouverte = c.id
                        } label: {
                            Ligne(titre: AssistantIa.titreConversation(c), detail: AssistantIa.detailConversation(c))
                        }
                        .frame(minHeight: 44)
                        .accessibilityIdentifier("ia-conv-ouvrir-\(c.id)")
                    }
                }
            }
        }
    }
}
#endif
