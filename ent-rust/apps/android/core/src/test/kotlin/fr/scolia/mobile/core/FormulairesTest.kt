package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Formulaires à remplir (socle 18, FO2 à FO3) : décodage du JSON serveur, visibilité, validation, corps envoyé. */
class FormulairesTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val structure = """{"formulaire_id":"f1","version_id":"v1","numero":2,"publiee":true,"champ_futur":1,"sections":[
      {"id":"s1","ordre":1,"titre":"Sortie","aide":null,"questions":[
        {"id":"q1","section_id":"s1","ordre":1,"type":"oui_non","libelle":"Allergie ?","aide":null,"obligatoire":true,"sensibilite":"C2",
         "options":[{"id":"o-oui","ordre":1,"libelle":"Oui"},{"id":"o-non","ordre":2,"libelle":"Non"}],"lignes":[],"conditions":[]},
        {"id":"q2","section_id":"s1","ordre":2,"type":"texte_court","libelle":"Laquelle ?","obligatoire":true,"longueur_max":10,
         "options":[],"lignes":[],"conditions":[{"id":"c1","depend_de_question_id":"q1","option_id":"o-oui","operateur":"egal"}]},
        {"id":"q3","section_id":"s1","ordre":3,"type":"accord","libelle":"Droit à l'image","obligatoire":true,"objet_accord_code":"image",
         "options":[],"lignes":[],"conditions":[]},
        {"id":"q4","section_id":"s1","ordre":4,"type":"nombre","libelle":"Pointure","obligatoire":false,"min_nombre":20.0,"max_nombre":50.0,
         "options":[],"lignes":[],"conditions":[]}]}]}"""

    private fun struct() = Json { ignoreUnknownKeys = true }.decodeFromString(FrmStructure.serializer(), structure)
    private val q = { id: String -> struct().sections[0].questions.first { it.id == id } }

    @Test
    fun decode_la_liste_et_la_structure() = runTest {
        val s = FauxServeur(mapOf(
            "GET /frm/a-repondre" to ReponseHttp(200, """[{"formulaire_id":"f1","titre":"Sortie","eleve_id":"e1","echeance":"2026-12-20T00:00:00Z","deja_repondu":true}]"""),
            "GET /frm/f1/eleves/e1" to ReponseHttp(200, structure),
        ))
        val l = client(s).formulairesARepondre()
        assertEquals("Sortie", l[0].titre)
        assertEquals("À rendre avant le 20/12/2026", Formulaires.libelleEcheance(l[0].echeance))
        assertEquals("Déjà répondu : vous pouvez corriger", Formulaires.libelleEtat(l[0]))
        val st = client(s).formulairePourRepondre("f1", "e1")
        assertEquals(4, st.sections[0].questions.size)
        assertEquals(2, st.numero)
    }

    @Test
    fun visibilite_comme_le_serveur() {
        val st = struct()
        assertFalse("q2" in Formulaires.visibles(st, emptyMap()))
        assertTrue("q2" in Formulaires.visibles(st, mapOf("q1" to FrmSaisie(options = setOf("o-oui")))))
        assertFalse("q2" in Formulaires.visibles(st, mapOf("q1" to FrmSaisie(options = setOf("o-non")))))
    }

    @Test
    fun obligatoire_limites_et_formats() {
        assertEquals("Réponse obligatoire.", Formulaires.erreur(q("q1"), null))
        assertNull(Formulaires.erreur(q("q4"), null))
        assertEquals("Au moins 20.", Formulaires.erreur(q("q4"), FrmSaisie("19")))
        assertEquals("Au plus 50.", Formulaires.erreur(q("q4"), FrmSaisie("51,5")))
        assertNull(Formulaires.erreur(q("q4"), FrmSaisie("38,5")))
        assertEquals("Réponse de 10 caractères au plus.", Formulaires.erreur(q("q2"), FrmSaisie("01234567890")))
        assertEquals("Choisissez une seule réponse.", Formulaires.erreur(q("q1"), FrmSaisie(options = setOf("inconnu"))))
    }

    @Test
    fun dates_et_heures() {
        assertEquals("2026-12-25", Formulaires.dateIso("25/12/2026"))
        assertEquals("2026-12-05", Formulaires.dateIso("2026-12-5"))
        assertNull(Formulaires.dateIso("31/02/2026"))
        assertNull(Formulaires.dateIso("demain"))
        assertEquals("08:30:00", Formulaires.heureIso("8h30"))
        assertEquals("08:00:00", Formulaires.heureIso("8h"))
        assertEquals("14:05:00", Formulaires.heureIso("14:05"))
        assertNull(Formulaires.heureIso("25:00"))
        assertNull(Formulaires.heureIso("midi"))
    }

    @Test
    fun accord_obligatoire_renvoie_vers_le_web_et_n_est_pas_envoye() {
        val st = struct()
        val saisies = mapOf("q1" to FrmSaisie(options = setOf("o-non")))
        assertEquals(listOf("q3"), Formulaires.aTerminerSurLeWeb(st, saisies).map { it.id })
        assertTrue(Formulaires.erreurs(st, saisies).isEmpty())
        val corps = Formulaires.corps("e1", st, saisies)
        assertEquals(listOf("q1"), corps.valeurs.map { it.questionId })
    }

    @Test
    fun corriger_une_reponse_deja_donnee_renvoie_vers_le_web_si_une_question_non_prise_en_charge_est_visible() {
        val st = struct()
        val saisies = mapOf("q1" to FrmSaisie(options = setOf("o-non")))
        assertEquals(listOf("q3"), Formulaires.aTerminerSurLeWeb(st, saisies, dejaRepondu = true).map { it.id })
        val info = FrmQuestion("qi", type = "information", libelle = "Info")
        assertTrue(Formulaires.informationSeule(info))
        assertTrue(Formulaires.erreur(info, null) == null)
    }

    @Test
    fun une_question_masquee_ne_part_pas() {
        val st = struct()
        val saisies = mapOf("q1" to FrmSaisie(options = setOf("o-non")), "q2" to FrmSaisie("arachide"))
        assertEquals(listOf("q1"), Formulaires.corps("e1", st, saisies).valeurs.map { it.questionId })
    }

    @Test
    fun repondre_envoie_le_corps_avec_la_cle() = runTest {
        val s = FauxServeur(mapOf("POST /frm/f1/repondre" to ReponseHttp(200, """{"soumission_id":"s9","version_numero":2,"remplace_une_reponse":true,"decisions":[]}""")))
        val saisies = mapOf("q1" to FrmSaisie(options = setOf("o-oui")), "q2" to FrmSaisie(" arachide "), "q4" to FrmSaisie("38,5"))
        val corps = Formulaires.corps("e1", struct(), saisies)
        val r = client(s).repondreFormulaire("f1", corps, cle = "k1")
        assertEquals("Votre réponse a été remplacée.", Formulaires.libelleRecu(r))
        val req = s.recues.single()
        assertEquals("k1", req.entetes["Idempotency-Key"])
        val j = Json.parseToJsonElement(req.corps!!).jsonObject
        assertEquals("e1", j["eleve_id"]!!.jsonPrimitive.content)
        val v = j["valeurs"]!!.jsonArray
        assertEquals(listOf("q1", "q2", "q4"), v.map { it.jsonObject["question_id"]!!.jsonPrimitive.content })
        assertEquals("arachide", v[1].jsonObject["texte"]!!.jsonPrimitive.content)
        assertEquals(38.5, v[2].jsonObject["nombre"]!!.jsonPrimitive.content.toDouble())
        assertEquals(Formulaires.intention("f1", corps), Formulaires.intention("f1", Formulaires.corps("e1", struct(), saisies)))
    }

    @Test
    fun sondage_anonyme_sans_eleve_ni_cle() = runTest {
        val s = FauxServeur(mapOf(
            "GET /frm/a-repondre" to ReponseHttp(200, """[{"formulaire_id":"f9","titre":"Climat","eleve_id":"e1","echeance":null,"deja_repondu":false,"anonyme":true}]"""),
            "POST /frm/f9/repondre-anonyme" to ReponseHttp(200, """{"enregistre":true,"notice":"..."}"""),
        ))
        val c = client(s)
        val a = c.formulairesARepondre()[0]
        assertTrue(a.anonyme)
        assertEquals("Sondage anonyme : à remplir", Formulaires.libelleEtat(a))
        assertEquals("Vous avez participé", Formulaires.libelleEtat(a.copy(dejaRepondu = true)))
        val corps = Formulaires.corpsAnonyme(FrmReponseBody("e1", listOf(FrmValeurBody("q1", optionIds = listOf("o-oui")))))
        val recu = c.repondreFormulaireAnonyme("f9", corps)
        assertTrue(recu.anonyme)
        assertTrue(Formulaires.libelleRecu(recu).contains("n'est pas reliée à votre nom"))
        // Rien qui identifie : le corps envoyé ne contient ni élève ni clé d'intention.
        val envoye = s.recues.last()
        assertFalse(envoye.corps.orEmpty().contains("eleve_id"))
    }
}
