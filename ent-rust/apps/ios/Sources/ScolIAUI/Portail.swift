#if os(iOS)
import ScolIACore
import SwiftUI

let ecranMonAccueil = EcranDeclare(.monAccueil) { EcranMonAccueil(modele: $0.modele) }

/// « Aujourd'hui » (socle 29, P8), miroir de `SectionAujourdhui` (Android) : les tuiles composées par le serveur. Une panne ne masque
/// pas le reste de l'accueil.
struct SectionAujourdhui: View {
    let modele: AppModele
    @State private var discret: Bool?
    @State private var lecture: Lecture<PageAujourdhui>?
    @State private var panne = false

    var body: some View {
        Section(Portail.traduire(modele.dictionnaire, "Aujourd'hui")) {
            if let l = lecture {
                if l.horsLigne {
                    Label("Hors ligne — données du \(l.horodatage.formatted(date: .abbreviated, time: .shortened)), en lecture seule.", systemImage: "wifi.slash").font(.footnote)
                }
                if let a = l.valeur.alerte {
                    VStack(alignment: .leading) {
                        Text("Consigne officielle").font(.headline).foregroundStyle(.red)
                        Text(a.consigne ?? "")
                    }
                }
                ForEach((l.valeur.bandeaux ?? []) + (l.valeur.bandeauxReplies ?? [])) { b in
                    Text("\(Portail.prefixe(b.gravite)) : \(b.texte ?? "")")
                }
                ForEach(Portail.utiles(l.valeur)) { tuile($0) }
                ForEach((l.valeur.liens ?? []).filter { ($0.lien ?? "").hasPrefix("https://") }, id: \.lien) { x in
                    if let u = URL(string: x.lien ?? "") { Link("\(x.libelle ?? "Lien") (s'ouvre dans le navigateur)", destination: u) }
                }
                if l.valeur.alerte == nil {
                    let d = l.valeur.modeDiscret ?? false
                    Button(Portail.traduire(modele.dictionnaire, Portail.boutonDetail(d))) { discret = !d }
                }
            } else if panne {
                Text("Votre journée est indisponible pour le moment.").font(.footnote)
            } else {
                ProgressView().accessibilityLabel("Chargement")
            }
        }
        .task(id: "\(String(describing: discret))#\(modele.versionPortail)") { @MainActor in await charger() }
    }

    private func tuile(_ t: TuileAccueil) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(t.titre ?? "").font(.headline)
            if !Portail.principal(t).isEmpty { Text(Portail.principal(t)) }
            ForEach(Array((t.lignes ?? []).enumerated()), id: \.offset) { _, x in Ligne(titre: x.libelle ?? "", detail: x.detail) }
        }
    }

    @MainActor private func charger() async {
        guard let lecteur = modele.lecteur else { return }
        panne = false
        do {
            lecture = try await lecteur.lire(Portail.chemin(discret: discret), PageAujourdhui.self)
            await modele.actualiserPortail()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            if !(Task.isCancelled || error is CancellationError) { panne = true }
        }
    }
}

/// Mes rappels, mes réglages, et signaler un problème. L'ordre des tuiles se règle sur le web.
struct EcranMonAccueil: View {
    let modele: AppModele
    @State private var message: String?
    @State private var erreur: String?
    @State private var envoi = false
    @State private var texte = ""
    @State private var avecDate = false
    @State private var echeance = Date()
    @State private var prefs: PreferencesPortail?
    @State private var nature = "probleme"
    @State private var retour = ""
    @State private var version = 0

    var body: some View {
        List {
            if let e = erreur { MessageErreur(texte: e) }
            if let m = message { Text(m) }
            Section {
                Chargeur(modele: modele, cle: "mes-rappels", charger: {
                    Lecture(valeur: try await modele.client!.mesRappels(), horsLigne: false, horodatage: Date())
                }) { l, recharger in
                    if l.isEmpty { Text(Portail.aucunRappel) }
                    ForEach(l) { r in rappel(r, recharger) }
                    TextField("À ne pas oublier", text: $texte)
                    Toggle("Avec une date", isOn: $avecDate)
                    if avecDate { DatePicker("Pour le", selection: $echeance, displayedComponents: .date) }
                    Button("Ajouter") { ajouter(recharger) }.disabled(envoi || Portail.rappelValide(texte) == nil)
                }
            } header: { Text("Mes rappels") } footer: { Text("Vous seul les lisez. Ils s'effacent à la fin de l'année scolaire.") }
            Section("Mes réglages") {
                Chargeur(modele: modele, cle: "mon-accueil", charger: {
                    Lecture(valeur: try await modele.client!.preferencesPortail(), horsLigne: false, horodatage: Date())
                }) { lues, _ in reglages(prefs ?? lues) }
            }
            Section {
                Picker("De quoi s'agit-il ?", selection: $nature) { ForEach(Portail.natures, id: \.code) { Text($0.libelle).tag($0.code) } }
                TextField("Votre message", text: $retour, axis: .vertical)
                Button("Envoyer") { signaler() }.disabled(envoi || retour.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                Chargeur(modele: modele, cle: "retours-\(version)", charger: {
                    Lecture(valeur: try await modele.client!.mesRetours(), horsLigne: false, horodatage: Date())
                }) { l, _ in
                    ForEach(l.prefix(10)) { r in
                        Ligne(titre: r.texte ?? "", detail: Portail.libelleEtatRetour(r.etat) + (r.reponse.map { " · Réponse : \($0)" } ?? ""))
                    }
                }
            } header: { Text("Signaler un problème ou proposer une idée") } footer: {
                Text("N'écrivez aucune donnée personnelle ici : pour parler d'un élève, utilisez la messagerie.")
            }
            Section {
                Text(Portail.mentionAccessibilite).font(.footnote)
                Text("L'ordre de votre accueil se règle sur le web, dans « Mon accueil ».").font(.footnote)
            }
        }
    }

    private func rappel(_ r: RappelPersonnel, _ recharger: @escaping () -> Void) -> some View {
        let fait = r.fait ?? false
        return HStack {
            Button {
                let corps = Portail.basculer(r)
                agir(corps.fait ? "Rappel fait." : "Rappel à refaire.") {
                    try await modele.cles.executer("rappel:\(r.id):\(corps.fait)") { (k: String) async throws -> Void in
                        try await modele.client!.modifierRappel(r.id, corps, cle: k)
                    }
                    recharger()
                }
            } label: { Image(systemName: fait ? "checkmark.circle.fill" : "circle") }
                .buttonStyle(.borderless).disabled(envoi)
                .accessibilityLabel(fait ? "Fait : \(r.texte ?? "")" : "À faire : \(r.texte ?? "")")
            VStack(alignment: .leading) {
                Text(r.texte ?? "").strikethrough(fait)
                if !Portail.detailRappel(r).isEmpty { Text(Portail.detailRappel(r)).font(.caption) }
            }
            Spacer()
            Button("Supprimer", role: .destructive) {
                agir("Rappel supprimé.") { try await modele.client!.supprimerRappel(r.id); recharger() }
            }.buttonStyle(.borderless).disabled(envoi).accessibilityLabel("Supprimer : \(r.texte ?? "")")
        }
    }

    @ViewBuilder private func reglages(_ p: PreferencesPortail) -> some View {
        let langues = p.langues ?? []
        if langues.count > 1 {
            Picker("Langue de l'accueil", selection: Binding(get: { p.langue ?? "fr" }, set: { regler(ReglerPortail(langue: $0)) })) {
                ForEach(langues) { Text($0.nom ?? $0.code).tag($0.code) }
            }.disabled(envoi)
        }
        Toggle("Mode discret : seulement des nombres sur l'accueil", isOn: Binding(get: { p.modeDiscret ?? false }, set: { regler(ReglerPortail(modeDiscret: $0)) })).disabled(envoi)
        Toggle("Ne pas laisser l'assistant lire mon accueil", isOn: Binding(get: { p.iaExclue ?? false }, set: { regler(ReglerPortail(iaExclue: $0)) })).disabled(envoi)
        Toggle("Ne pas compter mes ouvertures d'écran (le comptage ne dit jamais qui)", isOn: Binding(get: { p.mesureRefusee ?? false }, set: { regler(ReglerPortail(mesureRefusee: $0)) })).disabled(envoi)
    }

    private func regler(_ corps: ReglerPortail) {
        agir("Réglage enregistré.") {
            prefs = try await modele.client!.reglerPortail(corps)
            modele.versionPortail += 1
        }
    }

    private func ajouter(_ recharger: @escaping () -> Void) {
        guard let t = Portail.rappelValide(texte) else { return }
        let f = DateFormatter()
        f.calendar = Calendar(identifier: .gregorian)
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = "yyyy-MM-dd"
        let corps = EcrireRappel(texte: t, echeanceLe: avecDate ? f.string(from: echeance) : nil)
        agir("Rappel ajouté.") {
            _ = try await modele.cles.executer("rappel-creer:\(corps.texte):\(corps.echeanceLe ?? "")") { (k: String) async throws -> [RappelPersonnel] in
                try await modele.client!.creerRappel(corps, cle: k)
            }
            texte = ""
            avecDate = false
            recharger()
        }
    }

    private func signaler() {
        let corps = EnvoyerRetour(nature: nature, ecran: "mobile", texte: retour.trimmingCharacters(in: .whitespacesAndNewlines))
        agir(Portail.merci) {
            try await modele.cles.executer("retour:\(corps.nature):\(corps.texte)") { (k: String) async throws -> Void in
                try await modele.client!.envoyerRetour(corps, cle: k)
            }
            retour = ""
            version += 1
        }
    }

    private func agir(_ ok: String, _ bloc: @escaping @MainActor () async throws -> Void) {
        envoi = true
        Task { @MainActor in
            defer { envoi = false }
            erreur = nil
            message = nil
            do {
                try await bloc()
                message = ok
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch {
                if !(error is CancellationError) { erreur = error.localizedDescription }
            }
        }
    }
}
#endif
