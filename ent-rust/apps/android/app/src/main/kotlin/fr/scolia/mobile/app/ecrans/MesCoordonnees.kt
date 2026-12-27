package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.RadioButton
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.Role
import kotlinx.serialization.json.JsonObject
import fr.scolia.mobile.core.Traductions
import fr.scolia.mobile.core.mesPreferencesContact
import fr.scolia.mobile.core.definirMesPreferencesContact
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
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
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
import fr.scolia.mobile.core.Coordonnee
import fr.scolia.mobile.core.CoordonneeRemplacement
import fr.scolia.mobile.core.CoordonneeUsages
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MesCoordonnees
import fr.scolia.mobile.core.ajouterCoordonnee
import fr.scolia.mobile.core.mesCoordonnees
import fr.scolia.mobile.core.remplacerCoordonnee
import fr.scolia.mobile.core.retirerCoordonnee
import fr.scolia.mobile.core.usagesCoordonnee
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Mes coordonnées » (une ligne dans [RegistreEcrans]). */
val ecranMesCoordonnees = EcranDeclare(MesCoordonnees.MODULE) { m, _, _ -> EcranMesCoordonnees(m) }

// « Mes coordonnées » (socle 4, A2, famille et élève) : lire, ajouter, remplacer, régler les usages et retirer ses coordonnées.
// Le serveur juge tout (format, normalisation, vérification, droits). Données personnelles : lues à chaque ouverture, jamais en cache.

private sealed interface GesteCoordonnee {
    data object Ajout : GesteCoordonnee
    data class Valeur(val c: Coordonnee) : GesteCoordonnee
    data class Usages(val c: Coordonnee) : GesteCoordonnee
    data class Retrait(val c: Coordonnee) : GesteCoordonnee
}

@Composable
fun EcranMesCoordonnees(modele: AppModele) {
    val portee = rememberCoroutineScope()
    var geste by remember { mutableStateOf<GesteCoordonnee?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf<String?>(null) }
    val succes = setOf(MesCoordonnees.AJOUTEE, MesCoordonnees.REMPLACEE, MesCoordonnees.USAGES_ENREGISTRES, MesCoordonnees.RETIREE)

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mes coordonnées")
        Chargeur("mes-coordonnees", modele::sessionPerdue, {
            Lecture(modele.client!!.mesCoordonnees(), false, System.currentTimeMillis())
        }) { lues, recharger ->
            fun agir(ok: String, action: suspend () -> Unit) {
                envoi = true
                portee.launch {
                    message = null
                    try {
                        action()
                        message = ok
                        geste = null
                        recharger()
                    } catch (e: ErreurApi.NonAuthentifie) {
                        modele.sessionPerdue()
                    } catch (e: ErreurApi.AppliTropAncienne) {
                        geste = null
                        MiseAJour.exiger(e.message)
                    } catch (e: kotlinx.coroutines.CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        message = e.message ?: "L'opération n'a pas abouti."
                    } finally {
                        // Après un échec, le dialogue reste ouvert avec la saisie : rien n'est à réécrire.
                        envoi = false
                    }
                }
            }

            MessageErreur(message?.takeIf { it !in succes })
            message?.takeIf { it in succes }?.let { Text(it, Modifier.testTag("coordonnees-succes")) }
            if (lues.adressesMasquees) Text("Les adresses postales ne sont pas affichées pour ce compte.", style = MaterialTheme.typography.bodySmall)
            val v = MesCoordonnees.enVigueur(lues.coordonnees)
            if (v.isEmpty()) Text(MesCoordonnees.AUCUNE, Modifier.testTag("coordonnees-vide"))
            v.forEach { c ->
                Ligne(MesCoordonnees.libelleType(c.type) + (c.libelle?.takeIf { it.isNotBlank() }?.let { " · $it" } ?: ""), MesCoordonnees.libelleVerification(c), c.valeur)
                if (c.usages.isNotEmpty()) Text(c.usages.joinToString(" · ") { MesCoordonnees.libelleUsage(it) }, style = MaterialTheme.typography.bodySmall)
                OutlinedButton(enabled = !envoi, onClick = { message = null; geste = GesteCoordonnee.Valeur(c) }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("coordonnee-modifier-${c.id}")) { Text("Modifier la valeur") }
                OutlinedButton(enabled = !envoi, onClick = { message = null; geste = GesteCoordonnee.Usages(c) }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("coordonnee-usages-${c.id}")) { Text("Choisir les usages") }
                OutlinedButton(enabled = !envoi, onClick = { message = null; geste = GesteCoordonnee.Retrait(c) }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("coordonnee-retirer-${c.id}")) { Text("Retirer") }
                HorizontalDivider()
            }
            Button(enabled = !envoi, onClick = { message = null; geste = GesteCoordonnee.Ajout }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("coordonnee-ajouter")) { Text("Ajouter une coordonnée") }
            Text(MesCoordonnees.MENTION_WEB, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            LangueDesMessages(modele)

            val erreur = message?.takeIf { it !in succes }
            when (val g = geste) {
                null -> Unit
                is GesteCoordonnee.Ajout -> DialogueAjout(envoi, erreur, { geste = null }) { saisie ->
                    agir(MesCoordonnees.AJOUTEE) {
                        modele.cles.executer(MesCoordonnees.intentionAjouter(saisie)) { k -> modele.client!!.ajouterCoordonnee(saisie, k) }
                    }
                }
                is GesteCoordonnee.Valeur -> DialogueValeur(g.c, envoi, erreur, { geste = null }) { corps ->
                    agir(MesCoordonnees.REMPLACEE) {
                        modele.cles.executer(MesCoordonnees.intentionRemplacer(g.c.id, corps), MesCoordonnees.familleRemplacer(g.c.id)) { k -> modele.client!!.remplacerCoordonnee(g.c.id, corps, k) }
                    }
                }
                is GesteCoordonnee.Usages -> DialogueUsages(g.c, envoi, erreur, { geste = null }) { corps ->
                    agir(MesCoordonnees.USAGES_ENREGISTRES) {
                        modele.cles.executer(MesCoordonnees.intentionUsages(g.c.id, corps), MesCoordonnees.familleUsages(g.c.id)) { k -> modele.client!!.usagesCoordonnee(g.c.id, corps, k) }
                    }
                }
                is GesteCoordonnee.Retrait -> AlertDialog(
                    properties = DIALOGUE_SECURISE,
                    onDismissRequest = { if (!envoi) geste = null },
                    title = { Text("Retirer cette coordonnée ?") },
                    text = {
                        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            Text("${MesCoordonnees.libelleType(g.c.type)} : ${g.c.valeur}. L'établissement ne pourra plus vous joindre par ce moyen.")
                            MessageErreur(erreur)
                        }
                    },
                    confirmButton = {
                        TextButton(enabled = !envoi, modifier = Modifier.testTag("coordonnee-confirmer-retrait"), onClick = {
                            agir(MesCoordonnees.RETIREE) {
                                modele.cles.executer(MesCoordonnees.intention("retirer", g.c.id)) { k -> modele.client!!.retirerCoordonnee(g.c.id, k) }
                            }
                        }) { Text("Retirer") }
                    },
                    dismissButton = { TextButton(enabled = !envoi, onClick = { geste = null }) { Text("Retour") } },
                )
            }
        }
    }
}

@Composable
private fun DialogueAjout(envoi: Boolean, erreur: String?, fermer: () -> Unit, valider: (fr.scolia.mobile.core.CoordonneeSaisie) -> Unit) {
    var type by remember { mutableStateOf("email") }
    var valeur by remember { mutableStateOf("") }
    var libelle by remember { mutableStateOf("") }
    var usages by remember { mutableStateOf(listOf("notifications")) }
    val saisie = MesCoordonnees.saisie(type, valeur, libelle, usages)
    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { if (!envoi) fermer() },
        title = { Text("Ajouter une coordonnée") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                MessageErreur(erreur)
                MesCoordonnees.TYPES.forEach { (code, nom) ->
                    FilterChip(selected = type == code, onClick = { type = code }, label = { Text(nom) }, modifier = Modifier.heightIn(min = 48.dp).testTag("coordonnee-type-$code"))
                }
                OutlinedTextField(valeur, { valeur = it }, label = { Text("Valeur") }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("coordonnee-valeur"))
                OutlinedTextField(libelle, { libelle = it }, label = { Text("Libellé (facultatif)") }, singleLine = true, isError = !MesCoordonnees.libelleValide(libelle), modifier = Modifier.fillMaxWidth())
                MesCoordonnees.USAGES.forEach { (code, nom) ->
                    FilterChip(selected = code in usages, onClick = { usages = MesCoordonnees.basculer(usages, code) }, label = { Text(nom) }, modifier = Modifier.heightIn(min = 48.dp))
                }
            }
        },
        confirmButton = { TextButton(enabled = !envoi && saisie != null, modifier = Modifier.testTag("coordonnee-envoyer"), onClick = { saisie?.let(valider) }) { Text("Ajouter") } },
        dismissButton = { TextButton(enabled = !envoi, onClick = fermer) { Text("Retour") } },
    )
}

@Composable
private fun DialogueValeur(c: Coordonnee, envoi: Boolean, erreur: String?, fermer: () -> Unit, valider: (CoordonneeRemplacement) -> Unit) {
    var valeur by remember(c.id) { mutableStateOf(c.valeur) }
    var correction by remember(c.id) { mutableStateOf(false) }
    val v = MesCoordonnees.valeur(valeur)
    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { if (!envoi) fermer() },
        title = { Text("Modifier : ${MesCoordonnees.libelleType(c.type)}") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                MessageErreur(erreur)
                OutlinedTextField(valeur, { valeur = it }, label = { Text("Nouvelle valeur") }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("coordonnee-nouvelle-valeur"))
                FilterChip(selected = correction, onClick = { correction = !correction }, label = { Text("Simple faute de frappe") }, modifier = Modifier.heightIn(min = 48.dp))
            }
        },
        confirmButton = {
            TextButton(enabled = !envoi && v != null && v != c.valeur, modifier = Modifier.testTag("coordonnee-valider-valeur"), onClick = {
                v?.let { valider(CoordonneeRemplacement(it, if (correction) "correction" else "remplacement")) }
            }) { Text("Enregistrer") }
        },
        dismissButton = { TextButton(enabled = !envoi, onClick = fermer) { Text("Retour") } },
    )
}

@Composable
private fun DialogueUsages(c: Coordonnee, envoi: Boolean, erreur: String?, fermer: () -> Unit, valider: (CoordonneeUsages) -> Unit) {
    var usages by remember(c.id) { mutableStateOf(MesCoordonnees.usagesModifiables(c)) }
    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { if (!envoi) fermer() },
        title = { Text("Usages : ${MesCoordonnees.libelleType(c.type)}") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                MessageErreur(erreur)
                MesCoordonnees.USAGES.forEach { (code, nom) ->
                    FilterChip(selected = code in usages, onClick = { usages = MesCoordonnees.basculer(usages, code) }, label = { Text(nom) }, modifier = Modifier.heightIn(min = 48.dp))
                }
            }
        },
        confirmButton = {
            TextButton(enabled = !envoi, modifier = Modifier.testTag("coordonnee-valider-usages"), onClick = { valider(CoordonneeUsages(usages, c.principal)) }) { Text("Enregistrer") }
        },
        dismissButton = { TextButton(enabled = !envoi, onClick = fermer) { Text("Retour") } },
    )
}

/** Langue des messages (I-015). Sans dossier personnel lisible (compte sans préférences), rien n'est affiché. */
@Composable
private fun LangueDesMessages(modele: AppModele) {
    val portee = rememberCoroutineScope()
    var preferences by remember { mutableStateOf<JsonObject?>(null) }
    var choix by remember { mutableStateOf("fr") }
    var envoi by remember { mutableStateOf(false) }
    var retour by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) {
        try {
            val p = modele.client!!.mesPreferencesContact()
            preferences = p
            choix = Traductions.langueDe(p)
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            preferences = null
        }
    }
    val p = preferences ?: return
    HorizontalDivider()
    Titre("Langue des messages")
    Text("Les messages de l'établissement peuvent vous être traduits. Le message d'origine reste visible et fait foi.", style = MaterialTheme.typography.bodySmall)
    Traductions.LANGUES.forEach { (code, nom) ->
        Row(
            Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(selected = choix == code, role = Role.RadioButton, enabled = !envoi) { choix = code; retour = null },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            RadioButton(selected = choix == code, onClick = null)
            Text(nom, Modifier.padding(start = 8.dp))
        }
    }
    retour?.let { Text(it, Modifier.semantics { liveRegion = LiveRegionMode.Polite }) }
    Button(
        enabled = !envoi,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("langue-enregistrer"),
        onClick = {
            envoi = true
            portee.launch {
                try {
                    preferences = modele.client!!.definirMesPreferencesContact(Traductions.avecLangue(p, choix))
                    retour = "Langue enregistrée."
                } catch (e: ErreurApi.NonAuthentifie) {
                    modele.sessionPerdue()
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: Exception) {
                    retour = e.message ?: "L'opération n'a pas abouti."
                } finally {
                    envoi = false
                }
            }
        },
    ) { Text("Enregistrer la langue") }
}
