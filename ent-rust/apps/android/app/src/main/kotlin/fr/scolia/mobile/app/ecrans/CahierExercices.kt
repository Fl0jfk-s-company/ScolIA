package fr.scolia.mobile.app.ecrans

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ElementReponse
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.ExerciceEleve
import fr.scolia.mobile.core.ExercicesRegles
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.QuestionSujet
import fr.scolia.mobile.core.TentativeExercice
import fr.scolia.mobile.core.commencerExercice
import fr.scolia.mobile.core.exercicesDuTravail
import fr.scolia.mobile.core.repondreExercice
import fr.scolia.mobile.core.tentativeExercice
import fr.scolia.mobile.core.terminerExercice
import java.util.UUID
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** Exercices à correction automatique d'un travail (élève), ouverts depuis « À faire ». */
@Composable
fun ExercicesDuTravail(modele: AppModele, travailId: String, retour: () -> Unit) {
    val client = modele.client!!
    var courante by remember(travailId) { mutableStateOf<Pair<TentativeExercice, String>?>(null) }
    var erreur by remember(travailId) { mutableStateOf<String?>(null) }
    var occupe by remember(travailId) { mutableStateOf(false) }
    var rechargement by remember(travailId) { mutableStateOf(0) }
    val portee = rememberCoroutineScope()
    val ouverte = courante
    val fermer = {
        courante = null
        rechargement += 1
    }
    BackHandler { if (ouverte != null) fermer() else retour() }
    if (ouverte != null) {
        Passation(modele, ouverte.first, ouverte.second, fermer)
        return
    }
    TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retour au cahier de textes") }
    Titre("Exercices en ligne")
    Text("Le score affiché est une proposition, pas une note.", style = MaterialTheme.typography.bodySmall)
    erreur?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }) }

    fun demarrer(e: ExerciceEleve) {
        occupe = true
        erreur = null
        portee.launch {
            try {
                val appareil = UUID.randomUUID().toString()
                courante = client.commencerExercice(travailId, e.exerciceId, appareil) to appareil
            } catch (x: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (x: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(x.message)
            } catch (x: kotlinx.coroutines.CancellationException) {
                throw x
            } catch (x: Exception) {
                erreur = x.message ?: "L'exercice n'a pas pu s'ouvrir."
            } finally {
                occupe = false
            }
        }
    }

    Chargeur("exercices-$travailId#$rechargement", modele::sessionPerdue, {
        Lecture(client.exercicesDuTravail(travailId), false, System.currentTimeMillis())
    }) { liste, _ ->
        if (liste.isEmpty()) Text("Aucun exercice en ligne pour ce travail.")
        liste.forEach { e ->
            Card(Modifier.fillMaxWidth().padding(vertical = 4.dp)) {
                Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(e.titre, style = MaterialTheme.typography.titleMedium)
                    if (e.consigne.isNotBlank()) Text(e.consigne)
                    Text("${e.nbQuestions} question(s) · ${ExercicesRegles.points(e.bareme)} · ${ExercicesRegles.tentatives(e)}", style = MaterialTheme.typography.bodySmall)
                    e.dureeAccordeeMin?.let { Text("Durée accordée : $it minutes.", style = MaterialTheme.typography.bodySmall) }
                    e.dernierScore?.let { Text("Dernier score proposé : ${ExercicesRegles.score(it, e.bareme)}.") }
                    ExercicesRegles.action(e)?.let { libelle ->
                        Button(onClick = { demarrer(e) }, enabled = !occupe, modifier = Modifier.heightIn(min = 48.dp).testTag("exercice-${e.exerciceId}")) {
                            Text(libelle)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun Passation(modele: AppModele, depart: TentativeExercice, appareil: String, quitter: () -> Unit) {
    val client = modele.client!!
    var tentative by remember(depart.id) { mutableStateOf(depart) }
    val saisies = remember(depart.id) { mutableStateMapOf<String, List<ElementReponse>>().apply { depart.reponses.forEach { put(it.questionId, it.elements) } } }
    val envoyees = remember(depart.id) { mutableStateMapOf<String, List<ElementReponse>>().apply { depart.reponses.forEach { put(it.questionId, it.elements) } } }
    val corrections = remember(depart.id) { mutableStateMapOf<String, fr.scolia.mobile.core.CorrectionExercice>().apply { depart.corrections.forEach { put(it.questionId, it) } } }
    var erreur by remember(depart.id) { mutableStateOf<String?>(null) }
    var restantes by remember(depart.id) { mutableStateOf(depart.secondesRestantes) }
    var confirmer by remember(depart.id) { mutableStateOf(false) }
    var occupe by remember(depart.id) { mutableStateOf(false) }
    val verrou = remember(depart.id) { Mutex() }
    val portee = rememberCoroutineScope()
    val termine = tentative.termineeLe != null

    suspend fun prudemment(travail: suspend () -> Unit): Boolean = try {
        travail()
        true
    } catch (x: ErreurApi.NonAuthentifie) {
        modele.sessionPerdue()
        false
    } catch (x: ErreurApi.AppliTropAncienne) {
        MiseAJour.exiger(x.message)
        false
    } catch (x: kotlinx.coroutines.CancellationException) {
        throw x
    } catch (x: Exception) {
        erreur = x.message ?: "La réponse n'a pas été enregistrée."
        false
    }

    /** Une écriture à la fois, dans l'ordre des gestes : la dernière saisie passe en dernier. */
    suspend fun envoyer(question: String): Boolean = verrou.withLock {
        val elements = saisies[question] ?: return@withLock true
        if (envoyees[question] == elements) return@withLock true
        prudemment {
            val r = client.repondreExercice(tentative.id, question, appareil, elements)
            envoyees[question] = elements
            r.correction?.let { corrections[question] = it }
            erreur = null
        }
    }

    fun repondre(question: String, elements: List<ElementReponse>, toutDeSuite: Boolean) {
        saisies[question] = elements
        if (toutDeSuite) portee.launch { envoyer(question) }
    }

    LaunchedEffect(depart.id, termine) {
        while (!termine && restantes != null) {
            delay(1000)
            val r = (restantes ?: break) - 1
            restantes = maxOf(r, 0)
            if (r <= 0) {
                prudemment {
                    tentative = client.tentativeExercice(depart.id)
                    tentative.corrections.forEach { corrections[it.questionId] = it }
                }
                break
            }
        }
    }

    fun remettre() {
        occupe = true
        portee.launch {
            var ok = true
            for (q in tentative.questions) ok = envoyer(q.id) && ok
            if (ok) {
                prudemment {
                    tentative = client.terminerExercice(tentative.id, appareil)
                    tentative.corrections.forEach { corrections[it.questionId] = it }
                }
            }
            occupe = false
        }
    }

    TextButton(onClick = quitter, modifier = Modifier.heightIn(min = 48.dp)) { Text("Autres exercices") }
    Titre(tentative.titre)
    if (tentative.consigne.isNotBlank()) Text(tentative.consigne)
    if (!termine) {
        val n = ExercicesRegles.repondues(tentative.questions, saisies)
        Text("$n réponse(s) sur ${tentative.questions.size}" + (restantes?.let { " · temps restant ${ExercicesRegles.minuteur(it)}" } ?: ""))
    } else {
        tentative.scorePropose?.let { Text("Score proposé : ${ExercicesRegles.score(it, tentative.bareme)}.", style = MaterialTheme.typography.titleMedium) }
        Text("Exercice remis.", modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite })
    }
    erreur?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }) }
    tentative.questions.forEachIndexed { i, q ->
        Card(Modifier.fillMaxWidth().padding(vertical = 4.dp)) {
            Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text("Question ${i + 1} · ${ExercicesRegles.points(q.points)}", style = MaterialTheme.typography.labelLarge)
                Text(q.enonce)
                Question(q, saisies[q.id].orEmpty(), !termine && !occupe) { elements, immediat -> repondre(q.id, elements, immediat) }
                if (!termine && q.type in SAISIE_LIBRE) {
                    OutlinedButton(
                        onClick = { portee.launch { envoyer(q.id) } },
                        enabled = !occupe && saisies[q.id] != null && saisies[q.id] != envoyees[q.id],
                        modifier = Modifier.heightIn(min = 48.dp),
                    ) { Text(if (saisies[q.id] != null && saisies[q.id] == envoyees[q.id]) "Enregistré" else "Enregistrer la réponse") }
                }
                corrections[q.id]?.let { c ->
                    Text(ExercicesRegles.verdict(c), style = MaterialTheme.typography.titleSmall, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite })
                    ExercicesRegles.corrige(q, c).forEach { Text(it, style = MaterialTheme.typography.bodySmall) }
                }
            }
        }
    }
    if (!termine) {
        Button(onClick = { confirmer = true }, enabled = !occupe, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("exercice-remettre")) {
            Text("Remettre l'exercice")
        }
    }
    if (confirmer) {
        val manque = tentative.questions.size - ExercicesRegles.repondues(tentative.questions, saisies)
        AlertDialog(
            onDismissRequest = { confirmer = false },
            title = { Text("Remettre l'exercice ?") },
            text = { Text(if (manque > 0) "Il reste $manque question(s) sans réponse. La remise est définitive." else "La remise est définitive.") },
            confirmButton = { TextButton(onClick = { confirmer = false; remettre() }) { Text("Remettre") } },
            dismissButton = { TextButton(onClick = { confirmer = false }) { Text("Continuer") } },
        )
    }
}

private val SAISIE_LIBRE = setOf("courte", "numerique", "trous")

/** La saisie selon le type de question. `change(elements, toutDeSuite)`. */
@Composable
private fun Question(q: QuestionSujet, elements: List<ElementReponse>, actif: Boolean, change: (List<ElementReponse>, Boolean) -> Unit) {
    when (q.type) {
        "choix_unique", "vrai_faux" -> {
            val retenus = ExercicesRegles.choixRetenus(elements)
            q.choix.forEach { c ->
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(c.id in retenus, enabled = actif, role = Role.RadioButton) {
                        change(ExercicesRegles.elementsChoix(listOf(c.id)), true)
                    },
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    RadioButton(selected = c.id in retenus, onClick = null, enabled = actif)
                    Text(c.libelle, Modifier.padding(start = 8.dp))
                }
            }
        }
        "choix_multiple" -> {
            val retenus = ExercicesRegles.choixRetenus(elements)
            q.choix.forEach { c ->
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 48.dp).toggleable(c.id in retenus, enabled = actif, role = Role.Checkbox) { coche ->
                        change(ExercicesRegles.elementsChoix(if (coche) retenus + c.id else retenus - c.id), true)
                    },
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Checkbox(checked = c.id in retenus, onCheckedChange = null, enabled = actif)
                    Text(c.libelle, Modifier.padding(start = 8.dp))
                }
            }
        }
        "trous" -> {
            val valeurs = ExercicesRegles.trousSaisis(q.nbTrous, elements)
            valeurs.forEachIndexed { i, v ->
                OutlinedTextField(
                    v, { t -> change(ExercicesRegles.elementsTrous(valeurs.toMutableList().also { it[i] = t.take(200) }), false) },
                    label = { Text("Trou ${i + 1}") }, enabled = actif, singleLine = true, modifier = Modifier.fillMaxWidth(),
                )
            }
        }
        "association" -> {
            val paires = ExercicesRegles.paires(elements)
            q.choix.forEach { c ->
                Liste(c.libelle, paires[c.id] ?: "", q.propositions, actif) { v ->
                    change(ExercicesRegles.elementsAssociation(paires + (c.id to v)), true)
                }
            }
        }
        "ordre" -> {
            val positions = ExercicesRegles.positions(elements)
            q.choix.forEach { c ->
                Liste("Position de : ${c.libelle}", positions[c.id]?.toString() ?: "", (1..q.choix.size).map { it.toString() }, actif) { v ->
                    // La position reprise à un autre élément le laisse à replacer.
                    val n = v.toInt()
                    val suite = positions.filterValues { it != n } + (c.id to n)
                    ExercicesRegles.elementsOrdre(suite)?.let { change(it, true) }
                }
            }
        }
        else -> OutlinedTextField(
            ExercicesRegles.texteSaisi(elements), { change(ExercicesRegles.elementsTexte(it.take(500)), false) },
            label = { Text("Votre réponse") }, enabled = actif, modifier = Modifier.fillMaxWidth(),
        )
    }
}

@Composable
private fun Liste(libelle: String, valeur: String, options: List<String>, actif: Boolean, choisir: (String) -> Unit) {
    var ouverte by remember { mutableStateOf(false) }
    Text(libelle)
    OutlinedButton(onClick = { ouverte = true }, enabled = actif, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
        Text(valeur.ifEmpty { "Choisir" })
    }
    DropdownMenu(expanded = ouverte, onDismissRequest = { ouverte = false }) {
        options.forEach { o -> DropdownMenuItem(text = { Text(o) }, onClick = { ouverte = false; choisir(o) }) }
    }
}
