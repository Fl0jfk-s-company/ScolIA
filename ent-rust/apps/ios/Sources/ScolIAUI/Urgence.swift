#if os(iOS)
import ScolIACore
import SwiftUI

let ecranUrgence = EcranDeclare(.urgence) { EcranUrgence(modele: $0.modele, passkey: $0.me.passkeyCount > 0) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Un geste : exécute et rend le message à afficher ; la session perdue et l'appli trop ancienne sont traitées ici.
@MainActor
func gesteUrgence(_ modele: AppModele, succes: String?, _ bloc: () async throws -> Void) async -> String? {
    do {
        try await bloc()
        return succes
    } catch ErreurApi.nonAuthentifie {
        modele.sessionPerdue()
        return nil
    } catch ErreurApi.appliTropAncienne(let m) {
        modele.miseAJourRequise = m
        return nil
    } catch {
        return error.localizedDescription
    }
}

/// « Alerte d'urgence » (socle 8, N10), miroir d'`Urgence.kt` : déclencher en deux gestes (aperçu puis confirmation), exercice, point de
/// situation, fin d'alerte, « envoyée par erreur », suivi des accusés. Le serveur décide de tout (droit, audience, protections, texte
/// figé à l'aperçu). Tant qu'aucun fournisseur n'est branché, la remise est simulée et l'écran le dit. Rien en cache hors ligne.
struct EcranUrgence: View {
    let modele: AppModele
    var passkey = false
    @State private var version = 0
    @State private var message: String?
    /// La dernière alerte que j'ai envoyée, tant que je n'ai pas confirmé ni choisi « Plus tard ».
    @State private var aConfirmer: String?

    var body: some View {
        List {
            if let message { Section { Text(message).accessibilityIdentifier("urgence-message") } }
            if passkey, let id = aConfirmer {
                Section {
                    EncartConfirmationAlerte(modele: modele, confirmer: { p in try await modele.client!.urgenceConfirmer(id, preuve: p) }, fermer: { aConfirmer = nil })
                        .id(id)
                }
            }
            Chargeur(modele: modele, cle: "urgence-modeles-\(version)", charger: { direct(try await modele.client!.urgenceModeles()) }) { modeles, _ in
                let a = Urgence.modelesARevoir(modeles)
                if a > 0 {
                    Text(a == 1 ? "Un modèle de message n'a pas été relu depuis plus d'un an." : "\(a) modèles de message n'ont pas été relus depuis plus d'un an.").font(Academie.police(.footnote))
                }
                Declencheur(modele: modele, modeles: Urgence.declenchables(modeles), envoyee: envoyee, fini: fini)
            }
            Chargeur(modele: modele, cle: "urgence-alertes-\(version)", charger: { direct(try await modele.client!.urgenceAlertes()) }) { l, _ in
                Section("Alertes") {
                    if l.isEmpty { Text(Urgence.aucuneAlerte).accessibilityIdentifier("urgence-aucune") }
                    ForEach(Urgence.suivables(l)) { a in AlerteVue(modele: modele, a: a, version: version, envoyee: envoyee, fini: fini) }
                }
            }
        }
        .navigationTitle("Alerte d'urgence")
    }

    private func envoyee(_ id: String) { aConfirmer = id }

    private func fini(_ retour: String?) {
        message = retour
        version += 1
    }
}

private struct Declencheur: View {
    let modele: AppModele
    let modeles: [ModeleUrgence]
    let envoyee: (String) -> Void
    let fini: (String?) -> Void
    @State private var choix: String?
    @State private var exercice = false
    @State private var familles = false
    @State private var phrase = ""
    @State private var apercu: ApercuUrgence?
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        Section("Déclencher") {
            ForEach(modeles) { m in
                Button(choix == m.code ? "✓ \(m.titre)" : m.titre) { choix = m.code }
                    .disabled(envoi || apercu != nil)
                    .frame(minHeight: 44)
                    .accessibilityIdentifier("urgence-modele-\(m.code)")
            }
            if let code = choix, apercu == nil {
                Toggle("C'est un exercice", isOn: $exercice)
                    .onChange(of: exercice) { _, v in if !v { familles = false } }
                    .accessibilityIdentifier("urgence-exercice")
                if exercice { Toggle(Urgence.exerciceFamilles, isOn: $familles) }
                TextField("Phrase ajoutée (facultatif)", text: $phrase, axis: .vertical).lineLimit(2...6)
                    .onChange(of: phrase) { _, v in if v.count > Urgence.phraseMax { phrase = String(v.prefix(Urgence.phraseMax)) } }
                Button("Voir l'aperçu") { Task { await preparer(code) } }
                    .disabled(envoi || !Urgence.phraseValide(phrase))
                    .frame(minHeight: 44)
                    .accessibilityIdentifier("urgence-apercu")
                if let erreur { MessageErreur(texte: erreur) }
            }
            if let a = apercu {
                ConfirmationUrgence(modele: modele, a: a, annuler: { apercu = nil }, envoyee: envoyee) { retour in
                    apercu = nil
                    choix = nil
                    phrase = ""
                    // Le mode ne reste pas coché d'une alerte à la suivante.
                    exercice = false
                    familles = false
                    fini(retour)
                }
            }
        }
    }

    @MainActor
    private func preparer(_ code: String) async {
        envoi = true
        defer { envoi = false }
        // Message sur place : la saisie est gardée.
        erreur = await gesteUrgence(modele, succes: nil) {
            apercu = try await modele.client!.urgencePreparer(modele: code, exercice: exercice, avecFamilles: exercice && familles, phrase: phrase)
        }
    }
}

/// Deuxième geste : le texte exact de l'aperçu, l'audience comptée, la mention de simulation, puis la confirmation.
private struct ConfirmationUrgence: View {
    let modele: AppModele
    let a: ApercuUrgence
    let annuler: () -> Void
    let envoyee: (String) -> Void
    let fini: (String?) -> Void
    @State private var envoi = false

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(Urgence.apercuExplication).font(Academie.police(.footnote))
            Text(Urgence.badgeEnvoi(a.exercice)).font(Academie.police(.title2).bold()).foregroundStyle(a.exercice ? Color.accentColor : Color.red)
                .accessibilityIdentifier("urgence-mode")
            if !a.exercice { Text(Urgence.vraieAlerteExplication).font(Academie.police(.subheadline)) }
            Text(a.texte)
            Text(Urgence.resumeAudience(a.audience)).font(Academie.police(.subheadline))
            if a.remiseSimulee { Text(Urgence.simulee).font(Academie.police(.subheadline)).accessibilityIdentifier("urgence-simulee") }
            Button(Urgence.boutonConfirmer(a.exercice)) { Task { await confirmer() } }
                .disabled(envoi)
                .frame(minHeight: 44)
                .accessibilityIdentifier("urgence-confirmer")
            Button("Annuler", role: .cancel) { annuler() }.disabled(envoi).frame(minHeight: 44)
        }
        // Dans une liste, sans ce style, toucher la ligne déclencherait tous ses boutons à la fois.
        .buttonStyle(.borderless)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("urgence-confirmation")
    }

    @MainActor
    private func confirmer() async {
        envoi = true
        defer { envoi = false }
        var fait: AlerteUrgence?
        let r = await gesteUrgence(modele, succes: nil) {
            fait = try await modele.cles.executer(Urgence.intentionDeclencher(a.preparationId)) { k in try await modele.client!.urgenceDeclencher(a.preparationId, cle: k) }
        }
        if let u = fait { envoyee(u.id) }
        fini(r ?? fait.map(Urgence.messageApresEnvoi))
    }
}

private struct AlerteVue: View {
    let modele: AppModele
    let a: AlerteUrgence
    let version: Int
    let envoyee: (String) -> Void
    let fini: (String?) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if let b = Urgence.badge(a.exercice) { Text(b).font(Academie.police(.title2).bold()).foregroundStyle(Color.accentColor) }
            Text(a.texte)
            Text(Urgence.libelleStatut(a.statut, exercice: a.exercice)).font(Academie.police(.subheadline))
            Chargeur(modele: modele, cle: "urgence-suivi-\(a.id)-\(version)", charger: { direct(try await modele.client!.urgenceSuivi(a.id)) }) { s, _ in
                Text("Personnels : \(Urgence.taux(s.personnels))").accessibilityIdentifier("urgence-taux-personnels")
                if s.familles.total > 0 { Text("Familles : \(Urgence.taux(s.familles))") }
                if !s.sansAccuse.isEmpty {
                    Text("Sans confirmation après deux minutes :").font(Academie.police(.footnote))
                    ForEach(s.sansAccuse.prefix(20)) { p in Text("• \(p.nom ?? "Personne sans nom")").font(Academie.police(.footnote)) }
                    if s.sansAccuse.count > 20 { Text("et \(s.sansAccuse.count - 20) autres").font(Academie.police(.footnote)) }
                }
                if s.exclus > 0 || s.nonJoignables > 0 { Text(Urgence.resumeAudience(s.urgence.audience)).font(Academie.police(.footnote)) }
                ForEach(s.suites) { x in Text("\(Urgence.titreSuite(x.modele)) : \(x.texte)").font(Academie.police(.footnote)) }
            }
            if a.statut == "en_cours" { SuiteUrgence(modele: modele, a: a, envoyee: envoyee, fini: fini) }
        }
        .buttonStyle(.borderless)
    }
}

/// Point de situation, fin d'alerte, « envoyée par erreur » : même audience, mêmes deux gestes.
private struct SuiteUrgence: View {
    let modele: AppModele
    let a: AlerteUrgence
    let envoyee: (String) -> Void
    let fini: (String?) -> Void
    @State private var choix: String?
    @State private var phrase = ""
    @State private var apercu: ApercuUrgence?
    @State private var envoi = false
    @State private var erreur: String?

    private let suites = [(Urgence.modelePoint, "Point de situation"), (Urgence.modeleFin, "Fin d'alerte"), (Urgence.modeleErreur, "Envoyée par erreur")]

    var body: some View {
        if apercu == nil {
            ForEach(suites, id: \.0) { code, titre in
                Button(choix == code ? "✓ \(titre)" : titre) { choix = code }
                    .disabled(envoi)
                    .frame(minHeight: 44)
                    .accessibilityIdentifier("urgence-suite-\(code)")
            }
        }
        if let code = choix, apercu == nil {
            TextField(Urgence.phraseRequise(code) ? "Ce qui a changé (obligatoire)" : "Phrase ajoutée (facultatif)", text: $phrase, axis: .vertical).lineLimit(2...6)
                .onChange(of: phrase) { _, v in if v.count > Urgence.phraseMax { phrase = String(v.prefix(Urgence.phraseMax)) } }
            Button("Voir l'aperçu") { Task { await preparer(code) } }
                .disabled(envoi || !Urgence.phraseValide(phrase) || (Urgence.phraseRequise(code) && phrase.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty))
                .frame(minHeight: 44)
            if let erreur { MessageErreur(texte: erreur) }
        }
        if let ap = apercu {
            ConfirmationUrgence(modele: modele, a: ap, annuler: { apercu = nil }, envoyee: envoyee) { retour in
                apercu = nil
                choix = nil
                phrase = ""
                fini(retour)
            }
        }
    }

    @MainActor
    private func preparer(_ code: String) async {
        envoi = true
        defer { envoi = false }
        erreur = await gesteUrgence(modele, succes: nil) {
            apercu = try await modele.client!.urgencePreparer(modele: code, exercice: a.exercice, avecFamilles: false, phrase: phrase, suiteDe: a.id)
        }
    }
}

// ---------- Après l'envoi : « c'est bien moi », facultatif ----------

/// L'alerte est **déjà partie** : on propose seulement de confirmer avec la passkey, ou « Plus tard ». Sert aussi à la mise
/// en sûreté. Un échec ne change rien à l'alerte.
struct EncartConfirmationAlerte: View {
    let modele: AppModele
    let confirmer: (String) async throws -> Void
    let fermer: () -> Void
    @State private var envoi = false
    @State private var confirmee = false
    @State private var message: String?

    // Explicite : avec des états privés, l'initialiseur automatique ne serait pas visible de `MiseEnSurete.swift`.
    init(modele: AppModele, confirmer: @escaping (String) async throws -> Void, fermer: @escaping () -> Void) {
        self.modele = modele
        self.confirmer = confirmer
        self.fermer = fermer
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(Urgence.confirmerTitre).font(.headline)
            if let message { Text(message).accessibilityAddTraits(.updatesFrequently) }
            if !confirmee {
                Text(Urgence.confirmerFacultatif).font(.footnote)
                Button(Urgence.confirmerPasskey) { Task { await confirmerAvecPasskey() } }
                    .disabled(envoi)
                    .frame(minHeight: 44)
                    .accessibilityIdentifier("alerte-confirmer-passkey")
            }
            Button(confirmee ? "Fermer" : Urgence.plusTard) { fermer() }
                .disabled(envoi)
                .frame(minHeight: 44)
                .accessibilityIdentifier("alerte-confirmer-plus-tard")
        }
        // Dans une liste, sans ce style, toucher la ligne déclencherait tous ses boutons à la fois.
        .buttonStyle(.borderless)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("alerte-confirmer-auteur")
    }

    @MainActor
    private func confirmerAvecPasskey() async {
        envoi = true
        message = nil
        defer { envoi = false }
        do {
            let preuve = try await modele.client!.confirmerParPasskey(PasskeyApple(), rpId: LecteurRattachement.domaineScolia)
            try await confirmer(preuve)
            confirmee = true
            message = Urgence.confirmee
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            message = Urgence.nonConfirmee
        }
    }
}

// ---------- Alertes reçues : pour tous les rôles, dans « Mes notifications » ----------

/// « Alertes reçues » : l'alerte en cours en premier, et le geste « J'ai pris connaissance ».
struct SectionAlertesRecues: View {
    let modele: AppModele

    var body: some View {
        Chargeur(modele: modele, cle: "alertes-recues", charger: {
            Lecture(valeur: Urgence.trierRecues(try await modele.client!.mesAlertesUrgence()), horsLigne: false, horodatage: Date())
        }) { l, recharger in
            if !l.isEmpty {
                Section("Alertes reçues") {
                    let n = Urgence.aConfirmer(l)
                    if n > 0 { Text(n == 1 ? "Une alerte attend votre confirmation." : "\(n) alertes attendent votre confirmation.").font(Academie.police(.headline)) }
                    ForEach(l.prefix(10)) { a in CarteAlerteRecue(modele: modele, alerte: a, apres: recharger) }
                }
            }
        }
    }
}

/// Accueil : une alerte en cours s'affiche **tout de suite**, avant tout le reste, avec le geste « J'ai pris connaissance ».
/// Relue toutes les minutes tant que l'accueil est ouvert. Silencieux hors ligne ou en cas d'erreur : le push et la section
/// « Mes notifications » restent les autres voies, et un bandeau en erreur ne doit jamais gêner l'accueil.
///
/// La relecture est portée par la liste de l'accueil (`suivreAlertes`), pas par le bandeau : un `.task` posé sur un groupe
/// sans aucune ligne ne s'exécute jamais, et l'alerte ne serait jamais lue.
struct BandeauAlerteEnCours: View {
    let modele: AppModele
    let alertes: [AlerteRecue]
    let apres: () -> Void

    var body: some View {
        if !alertes.isEmpty {
            Section {
                ForEach(alertes.prefix(3)) { a in
                    CarteAlerteRecue(modele: modele, alerte: a, apres: apres)
                }
            }
            .accessibilityIdentifier("bandeau-alerte")
        }
    }

    @MainActor
    static func suivreAlertes(_ modele: AppModele, _ recu: @MainActor ([AlerteRecue]) -> Void) async {
        while !Task.isCancelled {
            if let l = try? await modele.client?.mesAlertesUrgence() { recu(Urgence.enCours(l)) }
            try? await Task.sleep(nanoseconds: Urgence.relectureAccueilNanos)
        }
    }
}

struct CarteAlerteRecue: View {
    let modele: AppModele
    let alerte: AlerteRecue
    let apres: () -> Void
    @State private var erreur: String?
    @State private var envoi = false

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if let b = Urgence.badge(alerte.exercice) { Text(b).font(Academie.police(.title2).bold()).foregroundStyle(Color.accentColor) }
            Text(alerte.texte)
            Text(Urgence.libelleStatut(alerte.statut, exercice: alerte.exercice)).font(Academie.police(.footnote))
            if let e = erreur { MessageErreur(texte: e) }
            if alerte.accuseLe == nil && alerte.statut == "en_cours" {
                Button("J'ai pris connaissance") { Task { await accuser() } }
                    .buttonStyle(.borderless).disabled(envoi)
                    .frame(minHeight: 44)
                    .accessibilityIdentifier("alerte-accuser-\(alerte.urgenceId)")
            } else if alerte.accuseLe != nil {
                Text("Pris en compte").font(Academie.police(.footnote))
            }
        }
    }

    @MainActor
    private func accuser() async {
        envoi = true
        defer { envoi = false }
        let r = await gesteUrgence(modele, succes: nil) {
            try await modele.cles.executer(Urgence.intentionAccuser(alerte.urgenceId)) { (k: String) async throws -> Void in try await modele.client!.accuserAlerteUrgence(alerte.urgenceId, cle: k) }
        }
        erreur = r
        apres()
    }
}
#endif
