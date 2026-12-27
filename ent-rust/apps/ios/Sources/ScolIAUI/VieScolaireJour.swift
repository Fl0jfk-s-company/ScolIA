#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

private enum OngletVs: String, CaseIterable, Identifiable {
    case file = "À faire", exclus = "Exclus de cours", absences = "Absences"
    var id: String { rawValue }
}

/// Geste en attente de confirmation.
private enum GesteVs: Identifiable {
    case cloturer(EntreeFile, String)
    case prevenir(EntreeFile, String)
    var id: String {
        switch self {
        case .cloturer(let e, let c): return "cloturer-\(e.cle)-\(c)"
        case .prevenir(let e, let r): return "prevenir-\(e.cle)-\(r)"
        }
    }
}

/// Vie scolaire du jour (socle 12, AS6 et AS14b-bis), miroir de `VieScolaireJour.kt` (écran) : la file du matin classée
/// par le serveur, les exclus de cours non arrivés, « je prends » / clôture d'une alerte, et « prévenir la famille
/// maintenant » (après confirmation : un avis part). Le détail des décisions et des courriers reste sur le web (D-003).
/// Jamais de cache hors ligne.
struct EcranVieScolaireJour: View {
    let modele: AppModele
    let monId: String
    @State private var onglet: OngletVs = .file

    var body: some View {
        VStack {
            Picker("Section", selection: $onglet) {
                ForEach(OngletVs.allCases) { Text($0.rawValue).tag($0) }
            }
            .pickerStyle(.segmented)
            .padding(.horizontal)
            switch onglet {
            case .file: FileDuMatinVue(modele: modele, monId: monId)
            case .exclus: ExclusVue(modele: modele)
            case .absences: AbsencesATraiterVue(modele: modele)
            }
        }
        .navigationTitle("Vie scolaire")
    }
}

private struct FileDuMatinVue: View {
    let modele: AppModele
    let monId: String
    @State private var version = 0
    @State private var categorie: String?
    @AppStorage("vs-tout-etablissement") private var toutEtablissement = false
    @State private var geste: GesteVs?
    @State private var envoi = false
    @State private var erreur: String?
    @State private var info: String?

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "file#\(version)", charger: { direct(try await modele.client!.fileDuMatin()) }) { complete, recharger in
                let f = VieScolaireJour.perimetre(complete, toutEtablissement: toutEtablissement)
                let compteurs = VieScolaireJour.compteurs(f)
                Section {
                    Text("Au \(dateFr(f.jour)) à \(Inclusion.heure(f.heureLocale)).").font(Academie.police(.footnote))
                    if !complete.mesClasses.isEmpty {
                        Toggle("Tout l'établissement", isOn: $toutEtablissement)
                    }
                    Picker("Catégorie", selection: Binding(get: { categorie ?? "" }, set: { categorie = $0.isEmpty ? nil : $0 })) {
                        Text("Tout (\(f.entrees.count))").tag("")
                        ForEach(VieScolaireJour.categories.filter { (compteurs[$0] ?? 0) > 0 }, id: \.self) { c in
                            Text("\(VieScolaireJour.libelleCategorie(c)) (\(compteurs[c] ?? 0))").tag(c)
                        }
                    }
                    if let e = erreur { MessageErreur(texte: e) }
                    if let i = info { Text(i).accessibilityIdentifier("vs-info") }
                }
                let lignes = VieScolaireJour.file(f, categorie: categorie)
                if lignes.isEmpty { Text("Rien à traiter pour le moment.") }
                ForEach(lignes) { e in ligne(e) }
                Button("Actualiser") { recharger() }
            }
        }
        .confirmationDialog(titre, isPresented: Binding(get: { geste != nil }, set: { if !$0 { geste = nil } }), titleVisibility: .visible) {
            switch geste {
            case .cloturer(let e, let code):
                Button("Clôturer") {
                    guard let a = e.alerteId else { return }
                    lancer(VieScolaireJour.intentionCloturer(a, code), succes: "Alerte clôturée.") { k in _ = try await modele.client!.traiterAlerte(a, code: code, cle: k) }
                }
            case .prevenir(let e, let raison):
                Button("Envoyer l'avis") {
                    guard let el = e.eleveId else { return }
                    lancer(VieScolaireJour.intentionPrevenir(el, raison), succes: nil) { k in
                        let r = try await modele.client!.prevenirMaintenant(el, raisonCode: raison, cle: k)
                        info = VieScolaireJour.messagePrevenir(r)
                    }
                }
            case nil: EmptyView()
            }
            Button("Annuler", role: .cancel) { geste = nil }
        } message: { Text(message) }
    }

    private var titre: String {
        switch geste {
        case .cloturer: return "Clôturer l'alerte ?"
        case .prevenir: return "Prévenir la famille maintenant ?"
        case nil: return ""
        }
    }

    private var message: String {
        switch geste {
        case .cloturer(let e, let code): return "\(VieScolaireJour.nomEleve(e)) : « \(VieScolaireJour.libelleCloture(code)) ». La ligne quitte la file."
        case .prevenir(let e, let r): return "Un avis part tout de suite aux responsables de \(VieScolaireJour.nomEleve(e)) (raison : \(VieScolaireJour.libelleRaisonPrevenir(r))). Il ne part qu'une fois par jour et par élève."
        case nil: return ""
        }
    }

    @ViewBuilder private func ligne(_ e: EntreeFile) -> some View {
        Section {
            Ligne(titre: VieScolaireJour.nomEleve(e), detail: VieScolaireJour.detail(e), droite: VieScolaireJour.libelleCategorie(e.categorie))
            if VieScolaireJour.prisParUnAutre(e, monId: monId) { Text("Pris en charge par un collègue.").font(Academie.police(.footnote)) }
            if VieScolaireJour.prisParMoi(e, monId: monId) { Text("Vous l'avez pris en charge.").font(Academie.police(.footnote)) }
            if VieScolaireJour.peutPrendre(e, monId: monId), let a = e.alerteId {
                Button("Je prends") {
                    lancer(VieScolaireJour.intentionPrendre(a), succes: "Alerte prise en charge pour quinze minutes.") { k in _ = try await modele.client!.prendreAlerte(a, cle: k) }
                }
                .disabled(envoi)
            }
            if VieScolaireJour.peutCloturer(e, monId: monId) {
                Menu("Clôturer l'alerte") {
                    ForEach(VieScolaireJour.clotures, id: \.self) { code in
                        Button(VieScolaireJour.libelleCloture(code)) { geste = .cloturer(e, code) }
                    }
                }
                .disabled(envoi)
            }
            if VieScolaireJour.peutPrevenir(e) {
                Menu("Prévenir la famille maintenant") {
                    ForEach(VieScolaireJour.raisonsPrevenir, id: \.self) { r in
                        Button(VieScolaireJour.libelleRaisonPrevenir(r)) { geste = .prevenir(e, r) }
                    }
                }
                .disabled(envoi)
            }
        }
    }

    /// Une écriture à la fois ; le résultat est annoncé à VoiceOver ; la session perdue ramène à la connexion.
    private func lancer(_ intention: String, succes: String?, _ bloc: @escaping (String) async throws -> Void) {
        guard !envoi else { return }
        envoi = true
        erreur = nil
        info = nil
        Task { @MainActor in
            defer { envoi = false; geste = nil }
            do {
                try await modele.cles.executer(intention) { k in try await bloc(k) }
                if let s = succes { info = s }
                if let i = info { UIAccessibility.post(notification: .announcement, argument: i) }
                version += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch ErreurApi.horsLigne {
                erreur = VieScolaireJour.messageCoupure
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

private struct ExclusVue: View {
    let modele: AppModele
    var body: some View {
        List {
            Chargeur(modele: modele, cle: "exclus", charger: { direct(try await modele.client!.exclusDuJour()) }) { x, recharger in
                Text("Élèves exclus de cours dont l'arrivée à la vie scolaire n'est pas confirmée.").font(Academie.police(.footnote))
                if x.exclus.isEmpty { Text("Aucun élève exclu en attente.") }
                ForEach(x.exclus) { e in
                    Ligne(titre: VieScolaireJour.libelleExclu(e), detail: VieScolaireJour.detailExclu(e), droite: e.urgent ? "Urgent" : nil)
                }
                Button("Actualiser") { recharger() }
            }
        }
    }
}

private struct AbsencesATraiterVue: View {
    let modele: AppModele
    var body: some View {
        List {
            Chargeur(modele: modele, cle: "vs", charger: { direct(try await modele.client!.absencesATraiter()) }) { liste, _ in
                if liste.isEmpty { Text("Rien à traiter.") }
                ForEach(liste) { a in
                    Ligne(titre: a.eleveLabel ?? "Élève", detail: "Du \(dateFr(a.debut)) au \(dateFr(a.fin)) · \(a.motif)", droite: a.statut)
                }
            }
            Text("Le traitement détaillé (décisions, courriers) se fait sur le web.").font(Academie.police(.footnote))
        }
    }
}
#endif
