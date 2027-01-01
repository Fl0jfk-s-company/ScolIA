package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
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
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AppelNuit
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Internat
import fr.scolia.mobile.core.InternatAppel
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.OuvertureAppelNuit
import fr.scolia.mobile.core.PointageEnAttente
import fr.scolia.mobile.core.VueAppelNuit
import fr.scolia.mobile.core.appelsNuit
import fr.scolia.mobile.core.cloturerAppelNuit
import fr.scolia.mobile.core.envoyerPointagesNuit
import fr.scolia.mobile.core.ouvrirAppelNuit
import fr.scolia.mobile.core.validerAppelNuit
import fr.scolia.mobile.core.vueAppelNuit
import kotlinx.coroutines.launch
import kotlinx.serialization.builtins.ListSerializer
import java.time.Instant
import java.time.LocalDateTime

/** Déclaration de l'écran « Internat : appel de nuit » (une ligne dans [RegistreEcrans]). */
val ecranInternatAppel = EcranDeclare(InternatAppel.MODULE) { m, c, _ ->
    EcranInternatAppel(m, c.espace.valideInternat)
}

// Appel de nuit (socle 41, I10) : la liste figée de l'appel, un geste par élève, clôture et validation. Sans réseau, les
// gestes sont gardés chiffrés avec leur heure puis envoyés ; l'appli n'applique aucune règle, le serveur juge.

@Composable
fun EcranInternatAppel(modele: AppModele, peutValider: Boolean) {
    var choisi by remember { mutableStateOf<String?>(null) }
    var version by remember { mutableIntStateOf(0) }
    val nuit = remember { InternatAppel.nuitEnCours(LocalDateTime.now()) }
    LaunchedEffect(Unit) { modele.relireJournalNuit(); version++ }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Internat : nuit du ${Internat.date(nuit)}")
        PointagesEnAttente(modele, version) { version++ }
        val id = choisi
        if (id == null) {
            ListeAppels(modele, nuit, version) { choisi = it }
        } else {
            OutlinedButton(onClick = { choisi = null; version++ }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retour aux appels") }
            VueAppel(modele, id, peutValider, version) { version++ }
        }
        Text(InternatAppel.MENTION_WEB, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** Envoie ou montre les gestes gardés sur le téléphone. */
@Composable
private fun PointagesEnAttente(modele: AppModele, version: Int, apres: () -> Unit) {
    val portee = rememberCoroutineScope()
    var message by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val n = remember(version) { modele.journalNuit.enAttente().size }
    if (n == 0) {
        message?.let { Text(it) }
        return
    }
    Text("$n pointage(s) enregistré(s) sur le téléphone, non envoyé(s).", Modifier.testTag("nuit-attente"))
    message?.let { Text(it) }
    Button(
        enabled = !envoi,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("nuit-envoyer"),
        onClick = {
            envoi = true
            portee.launch {
                try {
                    val r = modele.client!!.envoyerPointagesNuit(modele.journalNuit, modele.cles)
                    modele.enregistrerJournalNuit()
                    message = "${r.envoyes} envoyé(s), ${r.refuses} refusé(s), ${r.restants} en attente." +
                        (r.motif?.let { " $it" } ?: "")
                } catch (e: ErreurApi.NonAuthentifie) {
                    modele.sessionPerdue()
                } catch (e: ErreurApi.AppliTropAncienne) {
                    MiseAJour.exiger(e.message)
                } finally {
                    envoi = false
                    apres()
                }
            }
        },
    ) { Text("Envoyer maintenant") }
}

@Composable
private fun ListeAppels(modele: AppModele, nuit: String, version: Int, ouvrir: (String) -> Unit) {
    val portee = rememberCoroutineScope()
    var type by remember { mutableStateOf("soir") }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    Chargeur("internat-appels-$nuit-$version", modele::sessionPerdue, {
        val chemin = InternatAppel.cheminNuit(nuit)
        modele.lecteur?.lire(chemin, ListSerializer(AppelNuit.serializer()))
            ?: Lecture(modele.client!!.appelsNuit(nuit), false, System.currentTimeMillis())
    }) { appels, _ ->
        if (appels.isEmpty()) Text(InternatAppel.AUCUN_APPEL)
        appels.forEach { a ->
            Ligne(InternatAppel.libelleType(a.typeAppel), "${a.nbAttendus} attendus", droite = InternatAppel.libelleEtat(a.etat))
            OutlinedButton(onClick = { ouvrir(a.id) }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("nuit-appel-${a.id}")) {
                Text("Ouvrir ${InternatAppel.libelleType(a.typeAppel).lowercase()}")
            }
            HorizontalDivider()
        }
    }
    Titre("Commencer un appel")
    InternatAppel.TYPES.forEach { (code, libelle) ->
        FilterChip(selected = type == code, onClick = { type = code }, label = { Text(libelle) })
    }
    MessageErreur(erreur)
    Button(
        enabled = !envoi,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("nuit-commencer"),
        onClick = {
            envoi = true
            erreur = null
            portee.launch {
                try {
                    val corps = OuvertureAppelNuit(nuit, type)
                    val vue = modele.cles.executer("internat-ouvrir:$nuit:$type") { k -> modele.client!!.ouvrirAppelNuit(corps, k) }
                    ouvrir(vue.appel.id)
                } catch (e: ErreurApi.NonAuthentifie) {
                    modele.sessionPerdue()
                } catch (e: ErreurApi.AppliTropAncienne) {
                    MiseAJour.exiger(e.message)
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: Exception) {
                    erreur = e.message
                } finally {
                    envoi = false
                }
            }
        },
    ) { Text("Ouvrir l'appel") }
}

@Composable
private fun VueAppel(modele: AppModele, id: String, peutValider: Boolean, version: Int, apres: () -> Unit) {
    Chargeur("internat-appel-$id-$version", modele::sessionPerdue, {
        val chemin = InternatAppel.cheminVue(id)
        modele.lecteur?.lire(chemin, VueAppelNuit.serializer())
            ?: Lecture(modele.client!!.vueAppelNuit(id), false, System.currentTimeMillis())
    }) { brute, _ ->
        AppelDeNuit(modele, InternatAppel.appliquer(brute, modele.journalNuit.enAttente()), peutValider, apres)
    }
}

@Composable
private fun AppelDeNuit(modele: AppModele, v: VueAppelNuit, peutValider: Boolean, apres: () -> Unit) {
    val portee = rememberCoroutineScope()
    var message by remember(v.appel.id) { mutableStateOf<String?>(null) }
    var envoi by remember(v.appel.id) { mutableStateOf(false) }
    var confirmer by remember(v.appel.id) { mutableStateOf<String?>(null) }

    fun agir(action: suspend () -> String) {
        envoi = true
        portee.launch {
            try {
                message = action()
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                message = e.message ?: "L'opération n'a pas abouti."
            } finally {
                envoi = false
                confirmer = null
                apres()
            }
        }
    }

    fun pointer(eleve: String, marque: String) {
        modele.journalNuit.noter(PointageEnAttente(v.appel.id, eleve, marque, Instant.now().toString()))
        modele.enregistrerJournalNuit()
        agir {
            val r = modele.client!!.envoyerPointagesNuit(modele.journalNuit, modele.cles)
            modele.enregistrerJournalNuit()
            when {
                r.refuses > 0 -> "Pointage refusé. ${r.motif ?: ""}"
                r.restants > 0 -> "Sans réseau : pointage gardé sur le téléphone."
                else -> "Pointage enregistré."
            }
        }
    }

    Titre("${InternatAppel.libelleType(v.appel.typeAppel)} · ${InternatAppel.libelleEtat(v.appel.etat)}")
    Text(InternatAppel.resume(v), Modifier.testTag("nuit-resume"))
    message?.let { Text(it, Modifier.testTag("nuit-message")) }
    val ouvert = v.appel.etat == "ouvert"
    InternatAppel.ordonner(v.lignes).forEach { l ->
        Ligne(InternatAppel.nom(l), InternatAppel.lieu(l) + (l.permission?.let { " · Permission : $it" } ?: ""), droite = InternatAppel.libelleMarque(l.marque))
        if (l.conflit) Text("Deux pointages contradictoires : à vérifier.", color = MaterialTheme.colorScheme.error)
        if (l.renvoiInfirmerie) Text("Voir l'infirmerie.")
        if (ouvert) {
            InternatAppel.marquesPossibles(l.statut).forEach { (code, libelle) ->
                FilterChip(
                    selected = l.marque == code,
                    enabled = !envoi,
                    onClick = { pointer(l.eleveId, code) },
                    label = { Text(libelle) },
                    modifier = Modifier.testTag("nuit-${l.eleveId}-$code"),
                )
            }
        }
        HorizontalDivider()
    }
    if (ouvert) {
        Button(enabled = !envoi, onClick = { confirmer = "cloture" }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("nuit-clore")) {
            Text("Clore l'appel")
        }
    } else if (v.appel.etat == "clos" && peutValider) {
        Button(enabled = !envoi, onClick = { confirmer = "validation" }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("nuit-valider")) {
            Text("Valider l'appel")
        }
    }
    confirmer?.let { quoi ->
        val restants = modele.journalNuit.pour(v.appel.id).size
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) confirmer = null },
            title = { Text(if (quoi == "cloture") "Clore l'appel ?" else "Valider l'appel ?") },
            text = {
                Text(
                    if (restants > 0) "$restants pointage(s) ne sont pas encore envoyés : envoyez-les avant."
                    else "Les élèves non pointés ou absents ouvrent un cas selon la procédure.",
                )
            },
            confirmButton = {
                TextButton(enabled = !envoi && restants == 0, modifier = Modifier.testTag("nuit-confirmer"), onClick = {
                    agir {
                        if (quoi == "cloture") {
                            val r = modele.cles.executer("internat-cloture:${v.appel.id}") { k -> modele.client!!.cloturerAppelNuit(v.appel.id, k) }
                            InternatAppel.messageCloture(r.casOuverts.size)
                        } else {
                            val r = modele.cles.executer("internat-validation:${v.appel.id}") { k -> modele.client!!.validerAppelNuit(v.appel.id, k) }
                            InternatAppel.messageValidation(r)
                        }
                    }
                }) { Text("Confirmer") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { confirmer = null }) { Text("Retour") } },
        )
    }
}
