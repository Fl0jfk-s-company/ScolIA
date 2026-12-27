#if os(iOS)
import ScolIACore
import SwiftUI
import UserNotifications

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranNotifications = EcranDeclare(.notifications) { EcranNotifications(modele: $0.modele) }

/// Préférences de notification (socle 8), miroir de `Notifications.kt` : canaux, résumé quotidien, heures calmes et mes
/// derniers envois. Chaque personne règle les siennes ; le serveur valide. Rien en cache hors ligne.
struct EcranNotifications: View {
    let modele: AppModele

    var body: some View {
        Form {
            CeTelephone()
            SectionAlertesRecues(modele: modele)
            SectionDiffusionsRecues(modele: modele)
            SectionAvisRecus(modele: modele)
            Chargeur(modele: modele, cle: "notifications", charger: {
                let prefs = try await modele.client!.mesPreferencesNotif()
                let envois = try await modele.client!.mesEnvoisNotif()
                let fins = try await modele.client!.mesReglagesFinsNotif()
                return direct((prefs, envois, fins))
            }) { donnees, _ in
                Reglages(modele: modele, depart: donnees.0)
                Sujets(modele: modele, depart: donnees.2)
                Section("Mes derniers envois") {
                    if donnees.1.isEmpty { Text("Aucun envoi récent.") }
                    ForEach(donnees.1.prefix(30)) { e in
                        VStack(alignment: .leading) {
                            Text(e.titre)
                            Text(Notifications.libelleEnvoi(e)).font(Academie.police(.subheadline)).foregroundStyle(.secondary)
                        }
                        .accessibilityElement(children: .combine)
                    }
                }
            }
        }
        .navigationTitle("Mes notifications")
        .masqueSiCapture()
    }
}

/// Notifications sur ce téléphone : l'état de l'autorisation et le raccourci vers les Réglages quand elle est refusée.
private struct CeTelephone: View {
    @Environment(\.openURL) private var ouvrirURL
    @State private var statut: UNAuthorizationStatus?

    var body: some View {
        Section("Sur ce téléphone") {
            switch statut {
            case .denied:
                Text("Les notifications sont désactivées pour ScolIA.")
                Button("Les activer dans Réglages") {
                    if let url = URL(string: UIApplication.openNotificationSettingsURLString) { ouvrirURL(url) }
                }
            case .authorized, .provisional, .ephemeral:
                Text("Les notifications sont activées. Elles n'affichent jamais le détail : ouvrez ScolIA pour lire.")
            default:
                Text("L'autorisation vous est demandée à la connexion.")
            }
        }
        .task {
            // Hors d'une appli (tests, captures : pas de bundle d'application), le centre de notifications n'existe pas.
            guard Bundle.main.bundleURL.pathExtension == "app" else { return }
            statut = await UNUserNotificationCenter.current().notificationSettings().authorizationStatus
        }
    }
}

private struct Reglages: View {
    let modele: AppModele
    @State private var base: PreferencesNotif
    @State private var email: Bool
    @State private var sms: Bool
    @State private var push: Bool
    @State private var resume: String
    @State private var debut: String
    @State private var fin: String
    @State private var envoi = false
    @State private var erreur: String?
    @State private var enregistre = false

    init(modele: AppModele, depart p: PreferencesNotif) {
        self.modele = modele
        _base = State(initialValue: p)
        _email = State(initialValue: p.email); _sms = State(initialValue: p.sms); _push = State(initialValue: p.push)
        _resume = State(initialValue: p.resume)
        _debut = State(initialValue: p.calmeDebut.map(Notifications.heure) ?? "")
        _fin = State(initialValue: p.calmeFin.map(Notifications.heure) ?? "")
    }

    private var erreurCalme: String? { Notifications.erreurCalme(debut: debut, fin: fin) }
    private var nouveau: PreferencesNotif {
        Notifications.corps(email: email, sms: sms, push: push, resume: resume, debut: erreurCalme == nil ? debut : "", fin: erreurCalme == nil ? fin : "")
    }

    var body: some View {
        Section("Canaux") {
            Toggle("E-mail", isOn: $email).disabled(envoi)
            Toggle("Notification sur le téléphone", isOn: $push).disabled(envoi)
            Toggle(isOn: $sms) {
                VStack(alignment: .leading) {
                    Text("SMS")
                    Text("Désactivé tant que vous ne l'activez pas.").font(Academie.police(.footnote)).foregroundStyle(.secondary)
                }
            }
            .disabled(envoi)
        }
        Section("Fréquence") {
            Picker("Fréquence", selection: $resume) {
                Text("Au fil de l'eau").tag(Notifications.resumeImmediat)
                Text("Un résumé par jour").tag(Notifications.resumeQuotidien)
            }
            .pickerStyle(.inline)
            .disabled(envoi)
            if Notifications.resumeSansEffet(nouveau) {
                Text("Sans e-mail ni notification sur le téléphone, le résumé ne sera pas reçu.").foregroundStyle(.red)
            }
        }
        Section {
            TextField("De (22:00)", text: $debut).keyboardType(.numbersAndPunctuation).disabled(envoi)
            TextField("À (07:00)", text: $fin).keyboardType(.numbersAndPunctuation).disabled(envoi)
            if let e = erreurCalme { Text(e).foregroundStyle(.red) }
        } header: { Text("Heures calmes") } footer: { Text("Aucune notification pendant ces heures. Laissez vide pour les désactiver.") }
        Section {
            if let e = erreur { MessageErreur(texte: e) }
            if enregistre { Text("Réglages enregistrés.").font(Academie.police(.headline)).accessibilityAddTraits(.updatesFrequently) }
            Button("Enregistrer") { Task { await enregistrer() } }
                .disabled(envoi || erreurCalme != nil || nouveau == base)
        }
    }

    @MainActor
    private func enregistrer() async {
        let p = nouveau
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            _ = try await modele.cles.executer(Notifications.intention(p)) { (k: String) async throws -> PreferencesNotif in
                try await modele.client!.definirPreferencesNotif(p, cle: k)
            }
            base = p
            enregistre = true
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = Notifications.messageCoupure
        } catch {
            erreur = error.localizedDescription
        }
    }
}
/// Réglages par sujet et heures calmes de fin de semaine. Les alertes de santé et de sécurité partent toujours.
private struct Sujets: View {
    let modele: AppModele
    @State private var base: ReglagesFinsNotif
    @State private var lignes: [LigneNotif]
    @State private var debut: String
    @State private var fin: String
    @State private var envoi = false
    @State private var erreur: String?

    init(modele: AppModele, depart r: ReglagesFinsNotif) {
        self.modele = modele
        _base = State(initialValue: r)
        _lignes = State(initialValue: r.lignes)
        _debut = State(initialValue: r.calmeWeDebut.map(Notifications.heure) ?? "")
        _fin = State(initialValue: r.calmeWeFin.map(Notifications.heure) ?? "")
    }

    private var erreurCalme: String? { Notifications.erreurCalme(debut: debut, fin: fin) }
    private var nouveau: ReglagesFinsNotif {
        let ok = erreurCalme == nil
        return ReglagesFinsNotif(calmeWeDebut: ok ? Notifications.minutes(debut) : nil,
                                 calmeWeFin: ok ? Notifications.minutes(fin) : nil, lignes: lignes)
    }

    var body: some View {
        ForEach($lignes) { $l in
            Section(Notifications.libelleSujet(l.ligne)) {
                Toggle("Réglage particulier", isOn: $l.personnalise)
                if l.personnalise {
                    Toggle("E-mail", isOn: $l.email)
                    Toggle("Téléphone", isOn: $l.push)
                    Toggle("SMS", isOn: $l.sms)
                    Toggle("Résumé chaque matin", isOn: $l.quotidien)
                }
            }
            .disabled(envoi)
        }
        Section {
            TextField("De (22:00)", text: $debut).keyboardType(.numbersAndPunctuation).disabled(envoi)
            TextField("À (09:00)", text: $fin).keyboardType(.numbersAndPunctuation).disabled(envoi)
            if let e = erreurCalme { Text(e).foregroundStyle(.red) }
            if Notifications.sujetSansCanal(nouveau) { Text("Gardez au moins un canal sur chaque sujet.").foregroundStyle(.red) }
            if let e = erreur { MessageErreur(texte: e) }
            Button("Enregistrer les sujets") { Task { await enregistrer() } }
                .disabled(envoi || erreurCalme != nil || Notifications.sujetSansCanal(nouveau) || nouveau == base)
        } header: { Text("Samedi et dimanche") } footer: {
            Text("Heures calmes propres à la fin de semaine ; vide : comme en semaine. Les alertes de santé et de sécurité partent toujours.")
        }
    }

    @MainActor
    private func enregistrer() async {
        let r = nouveau
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            base = try await modele.cles.executer("notif-sujets:\(r)") { (k: String) async throws -> ReglagesFinsNotif in
                try await modele.client!.definirReglagesFinsNotif(r, cle: k)
            }
            lignes = base.lignes
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = Notifications.messageCoupure
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
