#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranDemandes = EcranDeclare(.demandes) { EcranDemandes(modele: $0.modele) }
let ecranDemandesAValider = EcranDeclare(.demandesAValider) { EcranDemandesAValider(modele: $0.modele) }
let ecranStages = EcranDeclare(.stages) { EcranStages(modele: $0.modele) }

/// Exécute un geste d'écriture sous confirmation, avec les mêmes issues partout : session perdue, appli trop ancienne, coupure
/// (message dédié), refus du serveur (message tel quel). Renvoie `nil` si le geste n'a pas abouti.
@MainActor
private func ecrire<T>(_ modele: AppModele, _ intention: String, erreur: @escaping (String?) -> Void, _ bloc: @escaping (ApiClient, String) async throws -> T) async -> T? {
    do {
        let r: T = try await modele.cles.executer(intention) { (k: String) in try await bloc(modele.client!, k) }
        return r
    } catch ErreurApi.nonAuthentifie {
        modele.sessionPerdue()
    } catch ErreurApi.appliTropAncienne(let m) {
        modele.miseAJourRequise = m
    } catch ErreurApi.horsLigne {
        erreur(Demandes.messageCoupure)
    } catch {
        erreur(error.localizedDescription)
    }
    return nil
}

private enum VueDemandes: String, CaseIterable, Identifiable {
    case mes = "Mes demandes"
    case deposer = "Déposer"
    case file = "Ma file"
    case copies = "Copies"
    var id: String { rawValue }
}

/// Demandes à l'établissement (socle N1), miroir de `Demandes.kt` : déposer une demande simple au guichet, suivre ses demandes et
/// les annuler ; pour un traitant, « Ma file » et la prise en charge. Le serveur juge tout. Aucune copie hors ligne.
struct EcranDemandes: View {
    let modele: AppModele
    @State private var vue: VueDemandes = .mes
    @State private var version = 0
    @State private var info: String?
    @State private var erreur: String?
    @State private var annulation: DemandeGuichet?
    @State private var prise: DemandeFile?
    @State private var confirmerAnnulation = false
    @State private var confirmerPrise = false
    @State private var envoi = false
    @State private var ouverte: String?

    var body: some View {
        if let id = ouverte {
            DossierDemandeVue(modele: modele, id: id) { ouverte = nil; version += 1 }
        } else {
            liste
        }
    }

    private var liste: some View {
        List {
            if let i = info { Section { Text(i).accessibilityAddTraits(.updatesFrequently) } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Section {
                Picker("Vue", selection: $vue) { ForEach(VueDemandes.allCases) { Text($0.rawValue).tag($0) } }
                    .pickerStyle(.segmented)
                    .onChange(of: vue) { _, _ in info = nil; erreur = nil }
            }
            switch vue {
            case .copies:
                VueCopies(modele: modele)
            case .mes:
                Chargeur(modele: modele, cle: "demandes-mes#\(version)", charger: { direct(Demandes.ordonner(try await modele.client!.mesDemandes())) }) { l, recharger in
                    if l.isEmpty { Text("Aucune demande.").font(Academie.police(.subheadline)) }
                    ForEach(l) { d in
                        HStack {
                            Button { ouverte = d.id } label: { Ligne(titre: Demandes.titre(d), detail: Demandes.detail(d)) }.buttonStyle(.plain)
                            if Demandes.annulable(d) {
                                Spacer()
                                Button("Annuler") { erreur = nil; annulation = d; confirmerAnnulation = true }.buttonStyle(.bordered)
                            }
                        }
                    }
                    Button("Actualiser") { recharger() }
                }
            case .deposer:
                DeposerDemande(modele: modele) { numero in
                    info = "Demande \(numero) déposée."
                    version += 1
                    vue = .mes
                }
            case .file:
                Chargeur(modele: modele, cle: "demandes-file#\(version)", charger: { direct(Demandes.ordonnerFile(try await modele.client!.maFileDemandes())) }) { l, recharger in
                    if l.isEmpty { Text("Aucune demande dans votre file.").font(Academie.police(.subheadline)) }
                    ForEach(l) { d in
                        HStack {
                            Button { ouverte = d.id } label: { Ligne(titre: Demandes.titreFile(d), detail: Demandes.detailFile(d)) }.buttonStyle(.plain)
                            if Demandes.prenable(d) {
                                Spacer()
                                Button("Prendre") { erreur = nil; prise = d; confirmerPrise = true }.buttonStyle(.bordered)
                            }
                        }
                    }
                    Button("Actualiser") { recharger() }
                }
            }
        }
        .navigationTitle("Demandes")
        .masqueSiCapture()
        .confirmationDialog(annulation.map { Demandes.questionAnnuler($0) } ?? "", isPresented: $confirmerAnnulation, titleVisibility: .visible) {
            Button("Annuler la demande", role: .destructive) { if let d = annulation { Task { await annuler(d) } } }
            Button("Retour", role: .cancel) {}
        } message: {
            Text("La demande est retirée ; vous pourrez en déposer une nouvelle.")
        }
        .confirmationDialog(prise.map { Demandes.questionPrendre($0) } ?? "", isPresented: $confirmerPrise, titleVisibility: .visible) {
            Button("Prendre en charge") { if let d = prise { Task { await prendre(d) } } }
            Button("Retour", role: .cancel) {}
        } message: {
            Text("La demande vous est attribuée ; le traitement se poursuit sur le web.")
        }
    }

    @MainActor
    private func annuler(_ d: DemandeGuichet) async {
        envoi = true
        defer { envoi = false; annulation = nil }
        let r = await ecrire(modele, Demandes.intention("annuler", d.id), erreur: { erreur = $0 }) { c, k in try await c.annulerDemande(d.id, version: d.version, cle: k) }
        if r != nil { info = "Demande \(d.numero) annulée." }
        version += 1
    }

    @MainActor
    private func prendre(_ d: DemandeFile) async {
        envoi = true
        defer { envoi = false; prise = nil }
        let r = await ecrire(modele, Demandes.intention("prendre", d.id), erreur: { erreur = $0 }) { c, k in try await c.prendreDemandeFile(d.id, version: d.version, cle: k) }
        if r != nil { info = "Demande \(d.numero) prise en charge." }
        version += 1
    }
}

private struct DeposerDemande: View {
    let modele: AppModele
    let onDepose: (String) -> Void
    @State private var choisie: NatureGuichet?
    @State private var objet = ""
    @State private var texte = ""
    @State private var erreur: String?
    @State private var envoi = false
    @State private var confirmer = false
    @State private var saisies: [String: String] = [:]

    private var corps: DepotDemandeBody? { Demandes.corps(nature: choisie, objet: objet, texte: texte, saisies: saisies) }

    var body: some View {
        Chargeur(modele: modele, cle: "demandes-guichet", charger: { direct(try await modele.client!.guichetDemandes()) }) { g, _ in
            Text(Demandes.avertissementUrgence).font(Academie.police(.footnote))
            Text("Que souhaitez-vous demander ?").font(Academie.police(.headline))
            ForEach(Demandes.nomsDeposables(g), id: \.code) { n in
                Button { choisie = n; erreur = nil; saisies = [:] } label: {
                    Ligne(titre: (choisie?.code == n.code ? "● " : "○ ") + n.libelle, detail: Demandes.descriptionNature(n))
                }.buttonStyle(.plain)
            }
            let web = Demandes.surLeWeb(g)
            if !web.isEmpty { Text("Sur le web : " + web.map(\.libelle).joined(separator: ", ") + ".").font(Academie.police(.footnote)) }
            ForEach(choisie?.champs ?? [], id: \.code) { c in
                let libelle = Demandes.libelleChamp(c.code) + (c.obligatoire ? " *" : "")
                let saisie = Binding(get: { saisies[c.code] ?? "" }, set: { saisies[c.code] = $0 })
                switch c.genre {
                case "liste":
                    Picker(libelle, selection: saisie) {
                        Text("Choisissez").tag("")
                        ForEach(c.options, id: \.self) { Text(Demandes.enMots($0)).tag($0) }
                    }
                case "oui_non":
                    Toggle(libelle, isOn: Binding(get: { saisies[c.code] == "oui" }, set: { saisies[c.code] = $0 ? "oui" : "" }))
                default:
                    TextField(libelle, text: saisie)
                }
            }
            TextField("Objet", text: $objet)
            TextField("Précisions (facultatif)", text: $texte, axis: .vertical).lineLimit(3...8)
            if let e = erreur { MessageErreur(texte: e) }
            Button("Déposer la demande") { erreur = nil; confirmer = true }.disabled(corps == nil || envoi)
        }
        .confirmationDialog("Déposer cette demande ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Déposer") { if let b = corps { Task { await deposer(b) } } }
            Button("Annuler", role: .cancel) {}
        } message: {
            if let b = corps { Text("\(choisie?.libelle ?? "") · \(b.objet)") }
        }
    }

    @MainActor
    private func deposer(_ b: DepotDemandeBody) async {
        envoi = true
        defer { envoi = false }
        if let r = await ecrire(modele, Demandes.intentionDepot(b), erreur: { erreur = $0 }, { c, k in try await c.deposerDemande(b, cle: k) }) {
            onDepose(r.numero)
        }
    }
}

/// La page d'une demande : le texte, les échanges et la réponse. Les fichiers joints se lisent sur le web.
private struct DossierDemandeVue: View {
    let modele: AppModele
    let id: String
    let onRetour: () -> Void
    @State private var version = 0
    @State private var reponse = ""
    @State private var erreur: String?
    @State private var envoi = false

    var body: some View {
        List {
            Button("Retour") { onRetour() }
            Chargeur(modele: modele, cle: "demande-\(id)#\(version)", charger: { direct(try await modele.client!.dossierDemande(id)) }) { d, _ in
                Section {
                    Text(d.objet ?? d.nature).font(Academie.police(.headline))
                    Text("\(d.numero) · \(d.nature) · \(Demandes.libelleStatut(d.statut))").font(Academie.police(.footnote))
                    if let n = d.demandeur { Text("Demandée par \(n)") }
                    if let t = d.texte { Text(t) }
                }
                Section("Échanges") {
                    if d.messages.isEmpty { Text("Aucun message pour le moment.").font(Academie.police(.subheadline)) }
                    ForEach(d.messages) { m in
                        Ligne(titre: m.texte ?? "Message retiré.", detail: m.auteur + " · " + Demandes.date(m.le) + (m.interne ? " · note interne" : ""))
                    }
                }
                if let e = erreur { MessageErreur(texte: e) }
                if d.peutRepondre {
                    TextField(d.coteService ? "Réponse au demandeur" : "Votre message", text: $reponse, axis: .vertical).lineLimit(3...8)
                    Button("Envoyer") { Task { await repondre() } }
                        .disabled(reponse.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || envoi)
                }
            }
        }
        .navigationTitle("Demande")
        .masqueSiCapture()
    }

    @MainActor
    private func repondre() async {
        envoi = true
        defer { envoi = false }
        erreur = nil
        let texte = reponse
        let r: Void? = await ecrire(modele, "demande-repondre:\(id):\(texte)", erreur: { erreur = $0 }) { c, k in try await c.ecrireDansDemande(id, texte: texte, cle: k) }
        if r != nil { reponse = ""; version += 1 }
    }
}

private enum VueValidation: String, CaseIterable, Identifiable {
    case hse = "HSE"
    case copies = "Copies"
    var id: String { rawValue }
}

/// Un geste sur une HSE en attente de confirmation.
private struct GesteHse: Identifiable {
    let code: String
    let libelle: String
    let question: String
    let motifObligatoire: Bool
    var id: String { code }
}

/// Décisions, miroir de `EcranDemandesAValider` : HSE (accorder, accorder en partie, refuser) et tirages de copies (valider, refuser).
struct EcranDemandesAValider: View {
    let modele: AppModele
    @State private var vue: VueValidation = .hse
    @State private var version = 0
    @State private var info: String?
    @State private var erreur: String?
    @State private var envoi = false
    @State private var enveloppe: EnveloppeHse?
    @State private var hse: LigneHse?
    @State private var choixHse = false
    @State private var geste: GesteHse?
    @State private var motifCode: String?
    @State private var motifDepassement = ""
    @State private var note = ""
    @State private var versions: [String: Int] = [:]
    @State private var volume = ""
    @State private var copies: LigneCopies?
    @State private var accepter = true

    var body: some View {
        List {
            if let i = info { Section { Text(i).accessibilityAddTraits(.updatesFrequently) } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Section {
                Picker("Vue", selection: $vue) { ForEach(VueValidation.allCases) { Text($0.rawValue).tag($0) } }
                    .pickerStyle(.segmented)
                    .onChange(of: vue) { _, _ in info = nil; erreur = nil }
            }
            switch vue {
            case .hse:
                Chargeur(modele: modele, cle: "valider-hse#\(version)", charger: {
                    enveloppe = try? await modele.client!.enveloppeHse()
                    versions = (try? await modele.client!.versionsFileDemandes()) ?? [:]
                    return direct(try await modele.client!.hseADecider())
                }) { l, recharger in
                    if let e = enveloppe { Text(DemandesAValider.resumeEnveloppe(e)).font(Academie.police(.subheadline)) }
                    if l.isEmpty { Text("Aucune demande d'HSE à décider.").font(Academie.police(.subheadline)) }
                    ForEach(l) { x in
                        Button { erreur = nil; info = nil; motifCode = nil; motifDepassement = ""; volume = ""; hse = x; choixHse = true } label: {
                            Ligne(titre: DemandesAValider.titreHse(x), detail: DemandesAValider.detailHse(x))
                        }.buttonStyle(.plain)
                    }
                    Button("Actualiser") { recharger() }
                }
            case .copies:
                Chargeur(modele: modele, cle: "valider-copies#\(version)", charger: { direct(try await modele.client!.copiesAValider()) }) { l, recharger in
                    if l.isEmpty { Text("Aucun tirage à valider.").font(Academie.police(.subheadline)) }
                    ForEach(l) { x in
                        Button { erreur = nil; info = nil; note = ""; accepter = true; copies = x } label: {
                            Ligne(titre: DemandesAValider.titreCopies(x), detail: DemandesAValider.detailCopies(x))
                        }.buttonStyle(.plain)
                    }
                    Button("Actualiser") { recharger() }
                }
            }
        }
        .navigationTitle("Demandes à valider")
        .masqueSiCapture()
        .confirmationDialog(hse.map { DemandesAValider.titreHse($0) } ?? "", isPresented: $choixHse, titleVisibility: .visible) {
            if let x = hse {
                let dep = DemandesAValider.depasse(x, enveloppe)
                Button("Accorder") { ouvrir(GesteHse(code: "accordee", libelle: "Accorder", question: DemandesAValider.questionHse(x, "Accorder"), motifObligatoire: dep)) }
                Button("Accorder en partie") { ouvrir(GesteHse(code: "accordee_partiellement", libelle: "Accorder en partie", question: DemandesAValider.questionHse(x, "Accorder en partie"), motifObligatoire: true)) }
                Button("Refuser", role: .destructive) { ouvrir(GesteHse(code: "refusee", libelle: "Refuser", question: DemandesAValider.questionHse(x, "Refuser"), motifObligatoire: true)) }
            }
            Button("Retour", role: .cancel) {}
        } message: {
            if let x = hse { Text(DemandesAValider.detailHse(x) + (DemandesAValider.depasse(x, enveloppe) ? "\nDépasse ce qui reste de l'enveloppe : un motif est obligatoire." : "")) }
        }
        .sheet(item: $geste) { g in feuilleHse(g) }
        .sheet(item: $copies) { x in feuilleCopies(x) }
    }

    private func ouvrir(_ g: GesteHse) {
        motifCode = nil
        motifDepassement = ""
        volume = ""
        geste = g
    }

    private func depasseDecision(_ g: GesteHse, _ x: LigneHse) -> Bool {
        g.code != "refusee" && DemandesAValider.depasse(x, enveloppe, volumeAccordeQuarts: g.code == "accordee_partiellement" ? DemandesAValider.quartsDepuisHeures(volume) : nil)
    }

    private func decision(_ g: GesteHse) -> DecisionHseBody? {
        guard let x = hse else { return nil }
        return DemandesAValider.decision(code: g.code, version: 0, motifCode: motifCode, volume: volume, depasse: depasseDecision(g, x), volumeDemande: x.volumeDemandeQuarts, motifDepassement: motifDepassement)
    }

    private func feuilleHse(_ g: GesteHse) -> some View {
        NavigationStack {
            Form {
                Section { Text(g.question) }
                if g.code == "accordee_partiellement" {
                    Section("Volume accordé (heures, ex. 1,5)") { TextField("Heures", text: $volume).keyboardType(.decimalPad) }
                }
                if g.code != "accordee" {
                    Section("Motif (obligatoire)") {
                        Picker("Motif", selection: $motifCode) {
                            Text("Choisir…").tag(String?.none)
                            ForEach(DemandesAValider.motifsDecision, id: \.code) { Text($0.libelle).tag(Optional($0.code)) }
                        }
                    }
                }
                if let x = hse, depasseDecision(g, x) {
                    Section("Dépasse ce qui reste de l'enveloppe : motif du dépassement (obligatoire)") {
                        TextField("Motif du dépassement", text: $motifDepassement, axis: .vertical).lineLimit(2...6)
                    }
                }
                Section {
                    Button(g.libelle) { Task { await decider(g) } }.disabled(envoi || decision(g) == nil)
                    Button("Retour", role: .cancel) { geste = nil }.disabled(envoi)
                }
            }
            .navigationTitle("Confirmer")
            .navigationBarTitleDisplayMode(.inline)
        }
        .masqueSiCapture()
    }

    private func feuilleCopies(_ x: LigneCopies) -> some View {
        NavigationStack {
            Form {
                Section { Text(DemandesAValider.questionCopies(x, accepter: accepter)); Text(DemandesAValider.detailCopies(x)).font(Academie.police(.footnote)) }
                Section { Toggle("Valider", isOn: $accepter) }
                Section(accepter ? "Note (facultatif)" : "Note (obligatoire pour un refus)") { TextField("Note", text: $note, axis: .vertical).lineLimit(1...4) }
                Section {
                    Button(accepter ? "Valider" : "Refuser") { Task { await validerCopies(x) } }.disabled(envoi || !DemandesAValider.noteCopies(note, accepter: accepter))
                    Button("Retour", role: .cancel) { copies = nil }.disabled(envoi)
                }
            }
            .navigationTitle("Confirmer")
            .navigationBarTitleDisplayMode(.inline)
        }
        .masqueSiCapture()
    }

    @MainActor
    private func decider(_ g: GesteHse) async {
        guard let x = hse, let d = decision(g) else { return }
        envoi = true
        erreur = nil
        defer { envoi = false; geste = nil; hse = nil }
        let m = (motifCode ?? "") + motifDepassement + volume
        let versionAffichee = versions[x.demandeId]
        let r = await ecrire(modele, DemandesAValider.intention(g.code, x.demandeId, motif: m), erreur: { erreur = $0 }) { (c: ApiClient, k: String) -> ResultatDecisionHse in
            guard let v = versionAffichee else { throw ErreurDemande.versionIntrouvable }
            return try await c.deciderHse(x.demandeId, d.avecVersion(v), cle: k)
        }
        if let r = r { info = "Demande \(x.numero) : décision enregistrée (\(DemandesAValider.duree(Int64(r.volumeAccordeQuarts))) accordées)." }
        version += 1
    }

    @MainActor
    private func validerCopies(_ x: LigneCopies) async {
        envoi = true
        erreur = nil
        defer { envoi = false; copies = nil; note = "" }
        let (a, m) = (accepter, note)
        let r = await ecrire(modele, DemandesAValider.intention("copies-\(a)", x.demandeId, motif: m), erreur: { erreur = $0 }) { c, k in
            try await c.validerCopies(x.demandeId, accepter: a, note: m, cle: k)
        }
        if r != nil { info = "Tirage \(x.numero) : \(a ? "validé" : "refusé")." }
        version += 1
    }
}

private enum ErreurDemande: LocalizedError {
    case versionIntrouvable
    var errorDescription: String? { Demandes.versionIntrouvable }
}

/// Périodes de stage de l'établissement, en lecture (socle 39, ST1), miroir de `EcranStages`.
struct EcranStages: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "stages-periodes", charger: { direct(PeriodesStage.ordonner(try await modele.client!.periodesStage())) }) { l, recharger in
                if l.isEmpty { Text(PeriodesStage.aucune).font(Academie.police(.subheadline)) }
                ForEach(l) { p in Ligne(titre: PeriodesStage.titre(p), detail: PeriodesStage.detail(p)) }
                Text("La création des périodes et le carnet d'organismes se font sur le web.").font(Academie.police(.footnote))
                Button("Actualiser") { recharger() }
            }
        }
        .navigationTitle("Stages")
        .masqueSiCapture()
    }
}
#endif
