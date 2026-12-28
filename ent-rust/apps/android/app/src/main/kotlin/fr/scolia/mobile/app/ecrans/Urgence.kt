package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.ActiviteCourante
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.BuildConfig
import fr.scolia.mobile.app.securite.PasskeyAndroid
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.core.AlerteRecue
import fr.scolia.mobile.core.AlerteUrgence
import fr.scolia.mobile.core.ApercuUrgence
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.ModeleUrgence
import fr.scolia.mobile.core.Urgence
import fr.scolia.mobile.core.accuserAlerteUrgence
import fr.scolia.mobile.core.confirmerParPasskey
import fr.scolia.mobile.core.mesAlertesUrgence
import fr.scolia.mobile.core.urgenceAlertes
import fr.scolia.mobile.core.urgenceConfirmer
import fr.scolia.mobile.core.urgenceDeclencher
import fr.scolia.mobile.core.urgenceModeles
import fr.scolia.mobile.core.urgencePreparer
import fr.scolia.mobile.core.urgenceSuivi
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Alerte d'urgence » (une ligne dans [RegistreEcrans]). */
val ecranUrgence = EcranDeclare(Urgence.MODULE) { m, c, _ -> EcranUrgence(m, passkey = c.me.passkeyCount > 0) }

// « Alerte d'urgence » (socle 8, N10) : déclencher en deux gestes (aperçu puis confirmation), exercice, point de situation, fin
// d'alerte, « envoyée par erreur », suivi des accusés. Le serveur décide de tout (droit, audience, protections, texte figé à
// l'aperçu). Tant qu'aucun fournisseur n'est branché, la remise est simulée et l'écran le dit. Rien en cache hors ligne.

private fun <T> directUrgence(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/** Un geste : exécute, relit, rend un message ; la session perdue et l'appli trop ancienne sont traitées ici. */
internal fun agirUrgence(
    modele: AppModele,
    portee: kotlinx.coroutines.CoroutineScope,
    succes: String?,
    echec: String,
    bloc: suspend () -> Unit,
    fini: (String?) -> Unit,
) {
    portee.launch {
        var retour: String? = succes
        try {
            bloc()
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: ErreurApi.AppliTropAncienne) {
            MiseAJour.exiger(e.message)
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            retour = e.message ?: echec
        }
        fini(retour)
    }
}

@Composable
fun EcranUrgence(modele: AppModele, passkey: Boolean = false) {
    var version by remember { mutableIntStateOf(0) }
    var message by remember { mutableStateOf<String?>(null) }
    // La dernière alerte que j'ai envoyée, tant que je n'ai pas confirmé ni choisi « Plus tard ».
    var aConfirmer by remember { mutableStateOf<String?>(null) }
    val envoyee: (String) -> Unit = { aConfirmer = it }
    val fini: (String?) -> Unit = { message = it; version++ }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        message?.let { Text(it, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("urgence-message")) }
        aConfirmer?.takeIf { passkey }?.let { id ->
            EncartConfirmationAlerte(modele, id, { preuve -> modele.client!!.urgenceConfirmer(id, preuve) }) { aConfirmer = null }
        }
        Chargeur("urgence-modeles-$version", modele::sessionPerdue, { directUrgence(modele.client!!.urgenceModeles()) }) { modeles, _ ->
            val a = Urgence.modelesARevoir(modeles)
            if (a > 0) Text(if (a == 1) "Un modèle de message n'a pas été relu depuis plus d'un an." else "$a modèles de message n'ont pas été relus depuis plus d'un an.", style = MaterialTheme.typography.bodySmall)
            Declencheur(modele, Urgence.declenchables(modeles), envoyee, fini)
        }
        HorizontalDivider()
        Text("Alertes", style = MaterialTheme.typography.titleMedium)
        Chargeur("urgence-alertes-$version", modele::sessionPerdue, { directUrgence(modele.client!!.urgenceAlertes()) }) { l, _ ->
            if (l.isEmpty()) Text(Urgence.AUCUNE_ALERTE, Modifier.testTag("urgence-aucune"))
            Urgence.suivables(l).forEach { AlerteVue(modele, it, version, envoyee, fini) }
        }
    }
}

@Composable
private fun Declencheur(modele: AppModele, modeles: List<ModeleUrgence>, envoyee: (String) -> Unit, fini: (String?) -> Unit) {
    var choix by remember { mutableStateOf<String?>(null) }
    var exercice by remember { mutableStateOf(false) }
    var familles by remember { mutableStateOf(false) }
    var phrase by remember { mutableStateOf("") }
    var apercu by remember { mutableStateOf<ApercuUrgence?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    Text("Déclencher", style = MaterialTheme.typography.titleMedium)
    modeles.forEach { m ->
        OutlinedButton(
            enabled = !envoi && apercu == null,
            onClick = { choix = m.code },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("urgence-modele-${m.code}"),
        ) { Text(if (choix == m.code) "✓ ${m.titre}" else m.titre) }
    }
    val code = choix
    if (code != null && apercu == null) {
        androidx.compose.foundation.layout.Row(verticalAlignment = androidx.compose.ui.Alignment.CenterVertically) {
            Checkbox(exercice, { exercice = it; if (!it) familles = false }, modifier = Modifier.testTag("urgence-exercice"))
            Text("C'est un exercice")
        }
        if (exercice) {
            androidx.compose.foundation.layout.Row(verticalAlignment = androidx.compose.ui.Alignment.CenterVertically) {
                Checkbox(familles, { familles = it })
                Text(Urgence.EXERCICE_FAMILLES)
            }
        }
        OutlinedTextField(
            phrase, { phrase = it.take(Urgence.PHRASE_MAX) },
            label = { Text("Phrase ajoutée (facultatif)") }, minLines = 2, modifier = Modifier.fillMaxWidth(),
        )
        OutlinedButton(
            enabled = !envoi && Urgence.phraseValide(phrase),
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("urgence-apercu"),
            onClick = {
                envoi = true
                erreur = null
                portee.launch {
                    try {
                        apercu = modele.client!!.urgencePreparer(code, exercice, exercice && familles, phrase)
                    } catch (e: ErreurApi.NonAuthentifie) {
                        modele.sessionPerdue()
                    } catch (e: ErreurApi.AppliTropAncienne) {
                        MiseAJour.exiger(e.message)
                    } catch (e: kotlinx.coroutines.CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        // Message sur place : la saisie est gardée.
                        erreur = e.message ?: "L'aperçu n'a pas pu être préparé."
                    }
                    envoi = false
                }
            },
        ) { Text("Voir l'aperçu") }
        fr.scolia.mobile.app.ui.MessageErreur(erreur)
    }
    apercu?.let { a ->
        ConfirmationUrgence(modele, a, { apercu = null }, envoyee) { retour ->
            apercu = null
            choix = null
            phrase = ""
            // Le mode ne reste pas coché d'une alerte à la suivante.
            exercice = false
            familles = false
            fini(retour)
        }
    }
}

/** Deuxième geste : le texte exact de l'aperçu, l'audience comptée, la mention de simulation, puis la confirmation. */
@Composable
private fun ConfirmationUrgence(modele: AppModele, a: ApercuUrgence, annuler: () -> Unit, envoyee: (String) -> Unit, fini: (String?) -> Unit) {
    var envoi by remember(a.preparationId) { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    Card(Modifier.fillMaxWidth().testTag("urgence-confirmation")) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(Urgence.APERCU_EXPLICATION, style = MaterialTheme.typography.bodySmall)
            Text(
                Urgence.badgeEnvoi(a.exercice), style = MaterialTheme.typography.titleLarge,
                color = if (a.exercice) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.error,
                modifier = Modifier.testTag("urgence-mode"),
            )
            if (!a.exercice) Text(Urgence.VRAIE_ALERTE_EXPLICATION, style = MaterialTheme.typography.bodyMedium)
            Text(a.texte, style = MaterialTheme.typography.bodyLarge)
            Text(Urgence.resumeAudience(a.audience), style = MaterialTheme.typography.bodyMedium)
            if (a.remiseSimulee) Text(Urgence.SIMULEE, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("urgence-simulee"))
            Button(
                enabled = !envoi,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("urgence-confirmer"),
                onClick = {
                    envoi = true
                    var fait: AlerteUrgence? = null
                    agirUrgence(
                        modele, portee, null, "L'alerte n'a pas été envoyée.",
                        { fait = modele.cles.executer(Urgence.intentionDeclencher(a.preparationId)) { k -> modele.client!!.urgenceDeclencher(a.preparationId, k) } },
                        { envoi = false; fait?.let { u -> envoyee(u.id) }; fini(it ?: fait?.let(Urgence::messageApresEnvoi)) },
                    )
                },
            ) { Text(Urgence.boutonConfirmer(a.exercice)) }
            OutlinedButton(enabled = !envoi, onClick = annuler, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Annuler") }
        }
    }
}

@Composable
private fun AlerteVue(modele: AppModele, a: AlerteUrgence, version: Int, envoyee: (String) -> Unit, fini: (String?) -> Unit) {
    Card(Modifier.fillMaxWidth().testTag("urgence-${a.id}")) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Urgence.badge(a.exercice)?.let { Text(it, style = MaterialTheme.typography.titleLarge, color = MaterialTheme.colorScheme.primary) }
            Text(a.texte, style = MaterialTheme.typography.bodyMedium)
            Text(Urgence.libelleStatut(a.statut, a.exercice), style = MaterialTheme.typography.titleSmall)
            Chargeur("urgence-suivi-${a.id}-$version", modele::sessionPerdue, { directUrgence(modele.client!!.urgenceSuivi(a.id)) }) { s, _ ->
                Text("Personnels : ${Urgence.taux(s.personnels)}", Modifier.testTag("urgence-taux-personnels"))
                if (s.familles.total > 0) Text("Familles : ${Urgence.taux(s.familles)}")
                if (s.sansAccuse.isNotEmpty()) {
                    Text("Sans confirmation après deux minutes :", style = MaterialTheme.typography.bodySmall)
                    s.sansAccuse.take(20).forEach { Text("• ${it.nom ?: "Personne sans nom"}", style = MaterialTheme.typography.bodySmall) }
                    if (s.sansAccuse.size > 20) Text("et ${s.sansAccuse.size - 20} autres", style = MaterialTheme.typography.bodySmall)
                }
                if (s.exclus > 0 || s.nonJoignables > 0) Text(Urgence.resumeAudience(s.urgence.audience), style = MaterialTheme.typography.bodySmall)
                s.suites.forEach { Text("${Urgence.titreSuite(it.modele)} : ${it.texte}", style = MaterialTheme.typography.bodySmall) }
            }
            if (a.statut == "en_cours") SuiteUrgence(modele, a, envoyee, fini)
        }
    }
}

/** Point de situation, fin d'alerte, « envoyée par erreur » : même audience, mêmes deux gestes. */
@Composable
private fun SuiteUrgence(modele: AppModele, a: AlerteUrgence, envoyee: (String) -> Unit, fini: (String?) -> Unit) {
    var choix by remember(a.id) { mutableStateOf<String?>(null) }
    var phrase by remember(a.id) { mutableStateOf("") }
    var apercu by remember(a.id) { mutableStateOf<ApercuUrgence?>(null) }
    var envoi by remember(a.id) { mutableStateOf(false) }
    var erreur by remember(a.id) { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    if (apercu == null) {
        listOf(Urgence.MODELE_POINT to "Point de situation", Urgence.MODELE_FIN to "Fin d'alerte", Urgence.MODELE_ERREUR to "Envoyée par erreur").forEach { (code, titre) ->
            OutlinedButton(
                enabled = !envoi,
                onClick = { choix = code },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("urgence-suite-$code"),
            ) { Text(if (choix == code) "✓ $titre" else titre) }
        }
    }
    val code = choix
    if (code != null && apercu == null) {
        OutlinedTextField(
            phrase, { phrase = it.take(Urgence.PHRASE_MAX) },
            label = { Text(if (Urgence.phraseRequise(code)) "Ce qui a changé (obligatoire)" else "Phrase ajoutée (facultatif)") },
            minLines = 2, modifier = Modifier.fillMaxWidth(),
        )
        OutlinedButton(
            enabled = !envoi && Urgence.phraseValide(phrase) && (!Urgence.phraseRequise(code) || phrase.isNotBlank()),
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
            onClick = {
                envoi = true
                erreur = null
                portee.launch {
                    try {
                        apercu = modele.client!!.urgencePreparer(code, a.exercice, false, phrase, a.id)
                    } catch (e: ErreurApi.NonAuthentifie) {
                        modele.sessionPerdue()
                    } catch (e: ErreurApi.AppliTropAncienne) {
                        MiseAJour.exiger(e.message)
                    } catch (e: kotlinx.coroutines.CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        // Message sur place : la saisie est gardée.
                        erreur = e.message ?: "L'aperçu n'a pas pu être préparé."
                    }
                    envoi = false
                }
            },
        ) { Text("Voir l'aperçu") }
        fr.scolia.mobile.app.ui.MessageErreur(erreur)
    }
    apercu?.let { ap ->
        ConfirmationUrgence(modele, ap, { apercu = null }, envoyee) { retour ->
            apercu = null
            choix = null
            phrase = ""
            fini(retour)
        }
    }
}

// ---------- Après l'envoi : « c'est bien moi », facultatif ----------

/**
 * L'alerte est **déjà partie** : on propose seulement de confirmer avec la passkey, ou « Plus tard ». Sert aussi à la mise
 * en sûreté. Un échec ne change rien à l'alerte.
 */
@Composable
internal fun EncartConfirmationAlerte(modele: AppModele, alerteId: String, confirmer: suspend (String) -> Unit, fermer: () -> Unit) {
    var envoi by remember(alerteId) { mutableStateOf(false) }
    var confirmee by remember(alerteId) { mutableStateOf(false) }
    var message by remember(alerteId) { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("alerte-confirmer-auteur")) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(Urgence.CONFIRMER_TITRE, style = MaterialTheme.typography.titleSmall)
            message?.let { Text(it, style = MaterialTheme.typography.bodyMedium) }
            if (!confirmee) {
                Text(Urgence.CONFIRMER_FACULTATIF, style = MaterialTheme.typography.bodySmall)
                OutlinedButton(
                    enabled = !envoi,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("alerte-confirmer-passkey"),
                    onClick = {
                        envoi = true
                        message = null
                        portee.launch {
                            try {
                                confirmer(modele.client!!.confirmerParPasskey(PasskeyAndroid(ActiviteCourante::exiger), BuildConfig.DOMAINE_SCOLIA))
                                confirmee = true
                                message = Urgence.CONFIRMEE
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (e: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(e.message)
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: Exception) {
                                message = Urgence.NON_CONFIRMEE
                            }
                            envoi = false
                        }
                    },
                ) { Text(Urgence.CONFIRMER_PASSKEY) }
            }
            TextButton(enabled = !envoi, onClick = fermer, modifier = Modifier.heightIn(min = 48.dp).testTag("alerte-confirmer-plus-tard")) {
                Text(if (confirmee) "Fermer" else Urgence.PLUS_TARD)
            }
        }
    }
}

// ---------- Alertes reçues : pour tous les rôles, dans « Mes notifications » ----------

/** « Alertes reçues » : l'alerte en cours en premier, et le geste « J'ai pris connaissance ». */
@Composable
fun SectionAlertesRecues(modele: AppModele) {
    var version by remember { mutableIntStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    Chargeur("alertes-recues-$version", modele::sessionPerdue, { directUrgence(Urgence.trierRecues(modele.client!!.mesAlertesUrgence())) }) { l, _ ->
        if (l.isEmpty()) return@Chargeur
        Text("Alertes reçues", style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 8.dp))
        erreur?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        val n = Urgence.aConfirmer(l)
        if (n > 0) Text(if (n == 1) "Une alerte attend votre confirmation." else "$n alertes attendent votre confirmation.", style = MaterialTheme.typography.titleSmall, modifier = Modifier.testTag("alertes-a-confirmer"))
        l.take(10).forEach { a -> CarteAlerteRecue(modele, a, portee, { erreur = it; version++ }) }
    }
}

/**
 * Accueil : une alerte en cours s'affiche **tout de suite**, avant tout le reste, avec le geste « J'ai pris connaissance ».
 * Relue toutes les minutes tant que l'accueil est ouvert. Silencieux hors ligne ou en cas d'erreur : le push et la section
 * « Mes notifications » restent les autres voies, et un bandeau en erreur ne doit jamais gêner l'accueil.
 */
@Composable
fun BandeauAlerteEnCours(modele: AppModele) {
    var version by remember { mutableIntStateOf(0) }
    var alertes by remember { mutableStateOf<List<AlerteRecue>>(emptyList()) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    LaunchedEffect(version) {
        while (true) {
            try {
                alertes = Urgence.enCours(modele.client!!.mesAlertesUrgence())
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                // On garde ce qui était affiché.
            }
            kotlinx.coroutines.delay(Urgence.RELECTURE_ACCUEIL_MS)
        }
    }
    if (alertes.isEmpty()) return
    Column(Modifier.testTag("bandeau-alerte"), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        erreur?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        alertes.take(3).forEach { a -> CarteAlerteRecue(modele, a, portee) { erreur = it; version++ } }
    }
}

@Composable
fun CarteAlerteRecue(modele: AppModele, a: AlerteRecue, portee: kotlinx.coroutines.CoroutineScope, fini: (String?) -> Unit) {
    var envoi by remember(a.urgenceId) { mutableStateOf(false) }
    Card(Modifier.fillMaxWidth().testTag("alerte-${a.urgenceId}")) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Urgence.badge(a.exercice)?.let { Text(it, style = MaterialTheme.typography.titleLarge, color = MaterialTheme.colorScheme.primary) }
            Text(a.texte, style = MaterialTheme.typography.bodyMedium)
            Text(Urgence.libelleStatut(a.statut, a.exercice), style = MaterialTheme.typography.bodySmall)
            if (a.accuseLe == null && a.statut == "en_cours") {
                Button(
                    enabled = !envoi,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("alerte-accuser-${a.urgenceId}"),
                    onClick = {
                        envoi = true
                        agirUrgence(
                            modele, portee, null, "La confirmation n'a pas abouti.",
                            { modele.cles.executer(Urgence.intentionAccuser(a.urgenceId)) { k -> modele.client!!.accuserAlerteUrgence(a.urgenceId, k) } },
                            { envoi = false; fini(it) },
                        )
                    },
                ) { Text("J'ai pris connaissance") }
            } else if (a.accuseLe != null) {
                Text("Pris en compte", style = MaterialTheme.typography.bodySmall)
            }
        }
    }
}
