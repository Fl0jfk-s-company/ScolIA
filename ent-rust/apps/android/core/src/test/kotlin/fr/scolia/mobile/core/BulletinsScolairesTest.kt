package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Bulletins scolaires de l'enfant, côté famille (socle 23, lecture seule). */
class BulletinsScolairesTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    private val liste = """[
      {"id":"b1","eleve_id":"e1","eleve_nom":"Durand","eleve_prenom":"Léa","periode_id":"p1","version":1,"statut":"publie","empreinte":"x","genere_le":"2026-01-10T10:00:00Z","publie_le":"2026-01-15T08:00:00Z"},
      {"id":"b2","eleve_id":"e1","eleve_nom":"Durand","eleve_prenom":"Léa","periode_id":"p2","version":2,"statut":"publie","empreinte":"y","genere_le":"2026-04-10T10:00:00Z","publie_le":"2026-04-20T08:00:00Z","motif":"Correction"}]"""

    private val detail = """{"bulletin":{"id":"b2","eleve_id":"e1","eleve_nom":"Durand","eleve_prenom":"Léa","periode_id":"p2","version":2,"statut":"publie","empreinte":"y","genere_le":"2026-04-10T10:00:00Z","publie_le":"2026-04-20T08:00:00Z"},
      "contenu":{"etablissement":"Lycée","eleve_nom":"Durand","eleve_prenom":"Léa","classe":"2nde A","periode_code":"T2","periode_libelle":"2e trimestre","date_debut":"2026-01-05","date_fin":"2026-03-31","arrondi":"demi","lignes":[
        {"matiere":"Français","coef":4.0,"moyenne":12.5,"moyenne_classe":11.0,"min":3.0,"max":18.0,"appreciation":"Bon travail"},
        {"matiere":"Arts","coef":1.0,"moyenne":null,"moyenne_classe":null,"min":null,"max":null,"appreciation":null}],
        "moyenne_generale":12.5,"moyenne_generale_classe":11.25,"appreciation_generale":"Très bien","conseil":{"appreciation":"Félicitations","mention":"Compliments","decision_code":null,"avis_orientation":null},
        "absences":3,"absences_non_justifiees":1,"retards":2,"version":2,"motif":null}}"""

    @Test
    fun module_pour_la_famille_et_l_eleve() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(MODULE_BULLETINS))
        assertTrue(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(MODULE_BULLETINS))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("cahier.ecrire", "mes_classes"))).contient(MODULE_BULLETINS))
    }

    @Test
    fun liste_ordre_et_titres() = runTest {
        val s = FauxServeur(mapOf("GET /evaluations/eleves/e1/bulletins" to ReponseHttp(200, liste)))
        val l = BulletinsScolaires.ordonner(client(s).bulletinsEleve("e1"))
        assertEquals(listOf("b2", "b1"), l.map { it.id })
        assertEquals("Bulletin (version 2)", BulletinsScolaires.titre(l[0]))
        assertEquals("Bulletin", BulletinsScolaires.titre(l[1]))
        assertEquals("Publié le 20/04/2026", BulletinsScolaires.detail(l[0]))
    }

    @Test
    fun pdf_en_octets() = runTest {
        assertEquals("/evaluations/bulletins/b2/pdf", BulletinsScolaires.pdf("b2"))
        val s = FauxServeur(mapOf("GET /evaluations/bulletins/b2/pdf" to ReponseHttp(200, "%PDF-1.4", octets = "%PDF-1.4".toByteArray())))
        assertTrue(CoffreDocuments.estPdf(client(s).bulletinPdf("b2")))
    }

    @Test
    fun detail_et_synthese() = runTest {
        val s = FauxServeur(mapOf("GET /evaluations/bulletins/b2" to ReponseHttp(200, detail)))
        val d = client(s).detailBulletin("b2")
        assertEquals("12,5 · classe 11 · coef. 4", BulletinsScolaires.ligne(d.contenu.lignes[0]))
        assertEquals("— · coef. 1", BulletinsScolaires.ligne(d.contenu.lignes[1]))
        assertEquals(
            listOf(
                "Moyenne générale : 12,5 (classe 11,25)",
                "Absences : 3 dont 1 non justifiées · retards : 2",
                "Appréciation générale : Très bien",
                "Mention : Compliments",
                "Conseil de classe : Félicitations",
            ),
            BulletinsScolaires.synthese(d.contenu),
        )
        assertEquals("—", BulletinsScolaires.note(null))
    }

    @Test
    fun rubriques_vides_absentes_et_remplies_lisibles() {
        assertEquals(emptyList<String>(), BulletinsScolaires.rubriques(RubriquesBulletin()))
        val r = RubriquesBulletin(stages = listOf(StageBulletin("2026-11-09", "2026-11-13", "Atelier")), attestations = listOf("ASSR 2"))
        assertEquals(listOf("Stage du 09/11/2026 au 13/11/2026 : Atelier", "Attestation : ASSR 2"), BulletinsScolaires.rubriques(r))
    }

    @Test
    fun presentation_choisie_par_l_etablissement() {
        val p = PresentationBulletin(coefficients = false, moyenneGenerale = false, absences = false, rang = 3, effectifClasse = 24)
        val l = LigneBulletin("Français", 4.0, 12.5, professeur = "M. Roux", evolution = -0.5)
        assertEquals("Français (M. Roux)", BulletinsScolaires.matiere(l))
        assertEquals("12,5 (−0,5)", BulletinsScolaires.ligne(l, p))
        assertEquals(
            listOf("Rang : 3 sur 24", "Retards : 2"),
            BulletinsScolaires.synthese(ContenuBulletin(retards = 2, presentation = p)),
        )
        assertEquals("", BulletinsScolaires.ligne(l.copy(moyenne = null, evolution = null), p.copy(sansNote = true)))
    }

    @Test
    fun demande_d_explication_composition_et_appels() = runTest {
        assertEquals(null, BulletinsScolaires.composer("mention", "", "   "))
        assertEquals(null, BulletinsScolaires.composer("mention", "", "x".repeat(1001)))
        val c = BulletinsScolaires.composer("inconnue", " Français ", " Pourquoi ? ")!!
        assertEquals(SaisieDemandeExplication("autre", "Français", "Pourquoi ?"), c)
        assertEquals(null, BulletinsScolaires.composer("mention", "  ", "ok")!!.matiere)
        val rep = """{"id":"d1","bulletin_id":"b2","eleve_id":"e1","cible":"appreciation","matiere":"Français","message":"Pourquoi ?","etat":"repondue","reponse":"Voici.","repondu_le":null,"cree_le":"2026-04-21T08:00:00Z"}"""
        val s = FauxServeur(mapOf(
            "GET /evaluations/bulletins/b2/demandes" to ReponseHttp(200, "[$rep]"),
            "POST /evaluations/bulletins/b2/demandes" to ReponseHttp(200, rep),
        ))
        val l = client(s).demandesBulletin("b2")
        assertEquals("Réponse reçue", BulletinsScolaires.etat(l[0]))
        assertEquals("Une appréciation · Français", BulletinsScolaires.intitule(l[0]))
        assertEquals("d1", client(s).demanderExplication("b2", c).id)
    }
}
