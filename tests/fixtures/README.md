# 테스트 픽스처 (QA-01)

배경 제거, 얼굴 블러, PDF 합치기·나누기, 한글→PDF 시험에 쓰는 파일이다. 실제 공문서와 개인정보(주민번호, 연락처 등)는 없다.

**저장소가 공개이므로 모든 파일을 커밋하면 안 된다.** 아래 구분을 따른다.

| 구분 | 대상 | 얻는 방법 |
|---|---|---|
| **커밋 가능** | 직접 만든 이미지 14개(1.2절), `pdf/` 26개, `hwp/` 8개, `scripts/`(`.venv` 제외), 이 README | 저장소에 포함 |
| **fetch 전용** | 내려받은 사진 55장(1.1절) | `fetch_images.py` |
| **생성 전용** | fetch 전용 사진을 가공한 이미지 20개(1.3절) | `gen_images.py` |

fetch 전용과 생성 전용 파일은 커밋, 릴리스 첨부, CI 아티팩트 업로드를 하지 않는다.

## 만드는 법

```bash
cd tests/fixtures/scripts
uv run python fetch_images.py   # 사진 55장, sha256 확인
uv run python gen_images.py     # 합성·가공 이미지 34개 (사진이 먼저 있어야 함)
uv run python gen_pdfs.py       # PDF 26개
uv run python gen_hwpx.py       # HWPX/HWP 8개 (gen_images.py의 로고 사용)
```

- 도구: pypdf(BSD), reportlab(BSD), Pillow(MIT-CMU), cryptography(Apache-2.0/BSD), python-hwpx(Apache-2.0), lxml(BSD). AGPL 도구는 쓰지 않는다.
- Commons가 축소본을 다시 만들면 `SHA256 MISMATCH`가 날 수 있다. 이미지를 눈으로 확인한 뒤 `--relock`으로 잠금 파일을 갱신한다.

## 1. 이미지 (`images/`)

얼굴 수는 사람이 눈으로 센 값이다. 범위로 적은 것은 옆얼굴, 가림, 흐림 때문에 기준에 따라 달라지므로 합격·불합격 판정에 바로 쓰지 말고, DS-10에서 얼굴 상자를 라벨링해 확정한다. 배경 제거의 정답 마스크는 없다(DS-03에서 작성).

### 1.1 내려받은 사진 (fetch 전용)

이유 표시: **U** = Unsplash에서 온 파일(42장). Commons에는 CC0로 적혀 있지만, 원출처의 게시 시점과 라이선스를 파일별로 확인하지 못했다. **P** = 실존 인물이 나오는 사진. 저작권과 별개로 초상권이 있어 공개 저장소에 두지 않는다(아동: `hair_04`, `hair_05`, `group_10`).

라이선스는 Wikimedia Commons 파일 페이지에 적힌 값이다. **PD** = 퍼블릭 도메인. **†** = Commons 분류에 "Images from Unsplash (review needed)"가 붙어 있는 파일(22장). 저작권 표기는 인물의 초상 사용 동의를 뜻하지 않는다. 내부 시험에만 쓰고 홍보물이나 화면 예시에는 쓰지 않는다.

| 파일 | 용도 | 기대 얼굴 수 | 라이선스 | 저작자 | 출처 | 크기 | 이유 |
|---|---|---|---|---|---|---|---|
| `portrait/portrait_01_closeup_man.jpg` | 인물 단독, 얼굴 클로즈업(정면) | 1 | CC0 † | William Stitt willpower | [Commons](https://commons.wikimedia.org/wiki/File:Face_portrait_(Unsplash).jpg) | 1920px | U+P |
| `portrait/portrait_02_woman_glasses.jpg` | 인물 단독, 안경, 철제 장식 배경 | 1 | CC0 † | Alesia Kazantceva saltnstreets | [Commons](https://commons.wikimedia.org/wiki/File:Portrait_(Unsplash).jpg) | 1920px | U+P |
| `portrait/portrait_03_man_dark_bg.jpg` | 인물 단독, 어두운 배경(회색 후드와 배경 대비 낮음) | 1 | CC0 | Ryan Holloway hollowaykryan | [Commons](https://commons.wikimedia.org/wiki/File:Bearded_man_in_hoodie_(Unsplash).jpg) | 1920px | U+P |
| `portrait/portrait_04_bw_curly.jpg` | 인물 단독, 흑백, 곱슬머리 | 1 | CC0 | Jeremy Bishop tidesinourveins | [Commons](https://commons.wikimedia.org/wiki/File:Curly_hair_and_freckles_man_(Unsplash).jpg) | 1920px | U+P |
| `portrait/portrait_05_studio_plain.jpg` | 인물 단독, 단색 스튜디오 배경(가장 쉬운 기준) | 1 | CC0 | michael m_minimal | [Commons](https://commons.wikimedia.org/wiki/File:Always_smile_(Unsplash).jpg) | 1920px | U+P |
| `portrait/portrait_06_asian_man_walking.jpg` | 인물 단독 전신, 복잡한 거리 배경, 얼굴 작음 | 1 (안쪽에 흐린 행인) | CC0 † | chuttersnap chuttersnap | [Commons](https://commons.wikimedia.org/wiki/File:Asian_man_and_duffel_(Unsplash).jpg) | 1920px | U+P |
| `portrait/portrait_07_elderly_bw.jpg` | 인물 단독, 흑백 노인, 무늬 셔츠 | 1 | CC0 † | Ton Henry binbin127 | [Commons](https://commons.wikimedia.org/wiki/File:Bald_man_in_floral_shirt_(Unsplash).jpg) | 1920px | U+P |
| `portrait/portrait_08_woman_fence_bw.jpg` | 인물 단독, 흑백, 철망 배경(얇은 선) | 1 (옆얼굴) | CC0 | Brooke Cagle brookecagle | [Commons](https://commons.wikimedia.org/wiki/File:Arkansas_woman_poses_(Unsplash).jpg) | 1920px | U+P |
| `portrait/portrait_09_man_vintage_car.jpg` | 인물 단독 반신, 자동차와 행인 배경 | 1 (배경에 흐린 행인 여럿) | CC0 † | Clem Onojeghuo clemono2 | [Commons](https://commons.wikimedia.org/wiki/File:Street_portrait_(Unsplash).jpg) | 1920px | U+P |
| `portrait/portrait_10_asian_woman.jpg` | 인물 단독, 동아시아 여성, 보케 배경 | 1 | CC0 † | AO yokoao | [Commons](https://commons.wikimedia.org/wiki/File:Japanese_women_(Unsplash).jpg) | 1920px | U+P |
| `portrait/portrait_11_low_key_smile.jpg` | 인물 단독, 로우키(검은 배경, 얼굴 일부 그림자) | 1 | CC0 † | Joel Mwakasege joelmwakasege | [Commons](https://commons.wikimedia.org/wiki/File:Friends_1_(Unsplash).jpg) | 1920px | U+P |
| `portrait/portrait_12_astronaut_official.jpg` | 인물 단독, 공식 증명사진형 + 성조기 배경 | 1 | PD | NASA | [Commons](https://commons.wikimedia.org/wiki/File:Kalpana_Chawla,_NASA_photo_portrait_in_orange_suit.jpg) | 1920px | P |
| `hair/hair_01_flower_crown.jpg` | 긴 머리 + 화관, 뒤 배경에 흐린 사람들 | 주 인물 0 (뒷모습), 배경에 흐린 얼굴 1~2 | CC0 | freestocks.org freestocks | [Commons](https://commons.wikimedia.org/wiki/File:Blonde_woman_in_a_floral_headband_(Unsplash).jpg) | 1920px | U+P |
| `hair/hair_02_braid.jpg` | 땋은 머리 뒷모습(얼굴 없음), 잔머리 | 0 | CC0 | Pete Bellis petebellis | [Commons](https://commons.wikimedia.org/wiki/File:Braided_Hair_(Unsplash).jpg) | 1920px | U+P |
| `hair/hair_03_long_colored.jpg` | 바람에 날리는 긴 염색 머리 | 1 | CC0 | Alex Sheldon slavewire | [Commons](https://commons.wikimedia.org/wiki/File:Colorful_Lips_and_Hair_(Unsplash).jpg) | 1920px | U+P |
| `hair/hair_04_curly_child.jpg` | 곱슬머리 아동 뒷모습, 하늘·바다 배경 | 0 | CC0 † | Max Goncharov gmax | [Commons](https://commons.wikimedia.org/wiki/File:Curly_blonde_boy_(Unsplash).jpg) | 1920px | U+P |
| `hair/hair_05_windblown_child.jpg` | 바람에 날리는 가는 머리카락, 아동 옆모습 | 0~1 (옆얼굴, 머리카락에 가림) | CC0 | Laura Aziz babypicturethis | [Commons](https://commons.wikimedia.org/wiki/File:Child_portrait_2016_(Unsplash).jpg) | 1920px | U+P |
| `hair/hair_06_bridal_veil.jpg` | 반투명 면사포 | 0~1 (일부만 보이는 옆얼굴) | CC0 † | Scott Webb scottwebb | [Commons](https://commons.wikimedia.org/wiki/File:Close-up_bride_in_a_veil_(Unsplash).jpg) | 1920px | U+P |
| `hair/hair_07_arctic_fox.jpg` | 털(북극여우), 흰 눈 배경과 대비 낮음 | 0 (사람 없음) | CC0 | Jonatan Pie | [Commons](https://commons.wikimedia.org/wiki/File:Posing_for_a_portrait_(Unsplash).jpg) | 1920px | U |
| `hair/hair_08_cat_whiskers.jpg` | 고양이 수염과 털 | 0 (사람 없음) | CC0 | Anton Petrov aptrov | [Commons](https://commons.wikimedia.org/wiki/File:Cat_portrait_(Unsplash).jpg) | 1920px | U |
| `hair/hair_09_dog_grass.jpg` | 개 털 + 풀잎 전경 | 0 (사람 없음) | CC0 | Razvan Antonescu razvanantonescu | [Commons](https://commons.wikimedia.org/wiki/File:Blonde_dog_in_grass_(Unsplash).jpg) | 1920px | U |
| `hair/hair_10_kea_feathers.jpg` | 새 깃털, 원경 배경 | 0 (사람 없음) | CC0 | Tomas Sobek tomas_nz | [Commons](https://commons.wikimedia.org/wiki/File:Bad_hair_day_for_a_mountain_parrot_Kea_(Unsplash).jpg) | 1920px | U |
| `hair/hair_11_burning_dandelion.jpg` | 민들레 솜털 + 불꽃(반투명), 검은 배경 | 0 (사람 없음) | CC0 † | Henry Be henry_be | [Commons](https://commons.wikimedia.org/wiki/File:Burning_dandelion_(Unsplash).jpg) | 1920px | U |
| `group/group_01_sts107_crew.jpg` | 공식 단체 사진, 정면 | 7 | PD | NASA | [Commons](https://commons.wikimedia.org/wiki/File:Crew_of_STS-107,_official_photo.jpg) | 1920px | P |
| `group/group_02_sts125_crew.jpg` | 일렬 전신 단체 사진, 얼굴 작음 | 7 | PD | NASA | [Commons](https://commons.wikimedia.org/wiki/File:STS-125_crew_portrait.jpg) | 1920px | P |
| `group/group_03_iss_exp1_crew.jpg` | 실내 단체, 얼굴 3개 | 3 | PD | NASA | [Commons](https://commons.wikimedia.org/wiki/File:ISS_Expedition_1_crew_portrait.jpg) | 1920px | P |
| `group/group_04_iss_exp33_crew.jpg` | 실내 단체, 복잡한 배경 | 6 | PD | NASA | [Commons](https://commons.wikimedia.org/wiki/File:ISS_Expedition_33_inflight_crew_portrait.jpg) | 1920px | P |
| `group/group_05_naca_staff_1940s.jpg` | 흑백 옛 단체 사진, 작은 얼굴 다수 | 15 | 알려진 저작권 제한 없음 | NASA on The Commons | [Commons](https://commons.wikimedia.org/wiki/File:NACA_Employees_Looking_Sharp_For_a_Staff_Photo_at_Ames_(7538112892).jpg) | 1920px | P |
| `group/group_06_regional_program.jpg` | 야외 단체 사진, 아주 작은 얼굴 다수 | 20 | CC0 | MirfayzbekAbdullayev | [Commons](https://commons.wikimedia.org/wiki/File:Kashkadarya_Regional_Program_2.jpg) | 1920px | P |
| `group/group_07_students_1900s_scan.jpg` | 옛 인쇄물 스캔, 작은 얼굴 다수(망점) | 16 | PD | Unknown author Unknown author | [Commons](https://commons.wikimedia.org/wiki/File:%E5%8A%A0%E5%B7%9E%E5%A4%A7%E5%AD%A6%E6%97%A5%E6%9C%AC%E4%BA%BA%E5%AD%A6%E7%94%9F.jpg) | 1920px | P |
| `group/group_08_fabrication_shop.jpg` | 흑백 작업장, 옆얼굴·가려진 얼굴 | 주요 3 (옆·비스듬), 배경까지 6~8 | PD | NASA Glenn Research Center | [Commons](https://commons.wikimedia.org/wiki/File:Female_Staff_Members_in_the_Fabrication_Shop_(GRC-1944-C-05380).jpg) | 1920px | P |
| `group/group_09_sts135_launchpad.jpg` | 야외 전신 단체, 작은 얼굴 | 4 | PD | Kim Shiflett | [Commons](https://commons.wikimedia.org/wiki/File:STS-135_crew_portrait_on_Launch_Pad_39A.jpg) | 1920px | P |
| `group/group_10_school_friends_bw.jpg` | 얼굴 2개, 크게, 맞닿음 | 2 | CC0 † | Aman Shrivastava amansks91 | [Commons](https://commons.wikimedia.org/wiki/File:Good_Old_School_Friends_(Unsplash).jpg) | 1920px | U+P |
| `group/group_11_two_elders_profile.jpg` | 마주 선 노인 2명, 옆얼굴 | 2 (옆얼굴) | CC0 † | Cristina Gottardi cristina_gottardi | [Commons](https://commons.wikimedia.org/wiki/File:Old_people_conversing_(Unsplash).jpg) | 1920px | U+P |
| `group/group_12_two_women_sunglasses.jpg` | 선글라스·모자로 일부 가림 | 2 (1명 옆얼굴) | CC0 † | Katie Treadway katietreadway | [Commons](https://commons.wikimedia.org/wiki/File:Photographer_Friends_(Unsplash).jpg) | 1920px | U+P |
| `group/group_13_campfire.jpg` | 원형으로 앉은 사람들, 옆·뒷모습 섞임 | 9 안팎 (옆·가림 포함) | CC0 † | Phil Coffman philcoffman | [Commons](https://commons.wikimedia.org/wiki/File:Happy_young_people_near_fire_(Unsplash).jpg) | 1920px | U+P |
| `group/group_14_tokyo_street.jpg` | 거리 군중, 크기 다양한 얼굴 | 실제 사람 약 15~20, 광고판 얼굴 별도 | CC0 | Jason Ortego jasonortego | [Commons](https://commons.wikimedia.org/wiki/File:Busy_Japanese_sidewalk_(Unsplash).jpg) | 1920px | U+P |
| `group/group_15_men_suits.jpg` | 선글라스 낀 남성 여럿 + 배경 군중 | 4 (배경에 일부 가린 사람 별도) | CC0 † | Mariya Georgieva mariyageorgieva | [Commons](https://commons.wikimedia.org/wiki/File:Men_in_colorful_suits_(Unsplash).jpg) | 1920px | U+P |
| `group/group_16_rollercoaster.jpg` | 아주 작은 얼굴 다수(롤러코스터) | 약 18 | CC0 † | Aaron Burden aaronburden | [Commons](https://commons.wikimedia.org/wiki/File:Excited_people_green_rollercoaster_(Unsplash).jpg) | 1920px | U+P |
| `group/group_17_concert_backlit.jpg` | 역광 실루엣 군중(얼굴 거의 안 보임) | 0~2 (흐린 연주자) | CC0 † | Melanie van Leeuwen strompictures | [Commons](https://commons.wikimedia.org/wiki/File:Front_row_audience_(Unsplash).jpg) | 1920px | U+P |
| `group/group_18_hands_no_faces.jpg` | 음식과 손만, 얼굴 없음(음성 대조군) | 0 | CC0 † | Dan Gold danielcgold | [Commons](https://commons.wikimedia.org/wiki/File:Friends_eating_lunch_in_diner_(Unsplash).jpg) | 1920px | U |
| `group/group_19_aerial_tiny_people.jpg` | 항공 사진, 사람은 점 크기(얼굴 0개 기대) | 0 | CC0 † | Sweet Ice Cream Photography sweeticecreamphotography | [Commons](https://commons.wikimedia.org/wiki/File:Little_group_(Unsplash).jpg) | 1920px | U |
| `group/group_20_backs_only.jpg` | 뒷모습 4명, 일부는 옆얼굴이 보임 | 0~3 (옆얼굴 일부) | CC0 † | Matheus Ferrero matheusferrero | [Commons](https://commons.wikimedia.org/wiki/File:Men_laughing_by_green_valley_(Unsplash).jpg) | 1920px | U+P |
| `object/object_01_chair.jpg` | 단순 배경의 의자 | 0 (사람 없음) | CC0 | Andrew Jasso andrewjasso | [Commons](https://commons.wikimedia.org/wiki/File:Black_Eames_Style_Chair_(Unsplash).jpg) | 1920px | U |
| `object/object_02_vintage_camera.jpg` | 제품 사진, 반사 금속 | 0 (사람 없음) | CC0 | Andrew Small andsmall | [Commons](https://commons.wikimedia.org/wiki/File:AGFA_vintage_camera_(Unsplash).jpg) | 1920px | U |
| `object/object_03_bicycle_spokes.jpg` | 자전거(가는 바퀴살, 구멍 뚫린 형태) | 0 (사람 없음) | CC0 | Adrian Flores princecycling | [Commons](https://commons.wikimedia.org/wiki/File:Bicycle_(Unsplash).jpg) | 1920px | U |
| `object/object_04_camera_dark.jpg` | 검은 물체 + 검은 배경(대비 낮음) | 0 (사람 없음) | CC0 | Dennis Klein klein2 | [Commons](https://commons.wikimedia.org/wiki/File:Black_Sony_camera_(Unsplash).jpg) | 1920px | U |
| `object/object_05_coffee_cup.jpg` | 컵과 받침, 나무 테이블 | 0 (사람 없음) | CC0 | Ross Parmly rparmly | [Commons](https://commons.wikimedia.org/wiki/File:Black_coffee_cup_(Unsplash).jpg) | 1920px | U |
| `object/object_06_pocket_watch.jpg` | 회중시계 + 가는 체인, 천 배경 | 0 (사람 없음) | CC0 † | photo-nic.co.uk nic chiro | [Commons](https://commons.wikimedia.org/wiki/File:Antique_pocket_watch_(Unsplash).jpg) | 1920px | U |
| `object/object_07_lucky_cats.jpg` | 같은 물체 여러 개, 흰 물체 | 0 (사람 없음) | CC0 † | Alain Pham alain_pham | [Commons](https://commons.wikimedia.org/wiki/File:Japanese_cat_figurines_(Unsplash).jpg) | 1920px | U |
| `object/object_08_vintage_car.jpg` | 자동차 후면, 번호판이 보임 | 0 (사람 없음) | CC0 | Demi Kwant iidemii | [Commons](https://commons.wikimedia.org/wiki/File:Blue_vintage_car_(Unsplash).jpg) | 1920px | U |
| `object/object_09_cactus_sunset.jpg` | 가시 많은 식물, 노을 배경 | 0 (사람 없음) | CC0 | Jason Blackeye jeisblack | [Commons](https://commons.wikimedia.org/wiki/File:Cactus_(Unsplash).jpg) | 1920px | U |
| `large/large_01_exp65_crew_20mp.jpg` | 원본 20.7MP 단체 사진 | 7 | PD | NASA | [Commons](https://commons.wikimedia.org/wiki/File:Expedition_65_inflight_crew_portrait_(1).jpg) | 원본 | P |
| `large/large_02_exp20_crew_36mp.jpg` | 원본 36.6MP 단체 사진 | 6 | PD | NASA | [Commons](https://commons.wikimedia.org/wiki/File:ISS_Expedition_20_Crew_Part_1.jpg) | 원본 | P |
| `large/large_03_tv_studio_36mp.jpg` | 원본 36.2MP, 방송 스튜디오 4인 | 3 + 옆얼굴 1 (거의 가림) | PD | U.S. Navy photo by Petty Officer 1st Class Brandon Roberson | [Commons](https://commons.wikimedia.org/wiki/File:Expeditionary_Strike_Group_3_Leadership_Joins_Fox_5_Morning_News_to_Speak_on_the_Recovery_of_NASA%E2%80%99s_Artemis_II_Crew_and_Space_Capsule_(9612661).jpg) | 원본 | P |

다운로드 URL, 원본 sha1, 저장 파일 sha256은 `scripts/image_sources.json`과 `scripts/images.lock.json`에 있다.

### 1.2 직접 만든 이미지 (커밋 가능)

출처는 모두 `scripts/gen_images.py`이고 외부 사진을 쓰지 않았다. 프로젝트 자체 저작물이며 CC0로 공개할 것을 제안한다. 로고와 도장은 가상이다. 얼굴 수는 모두 0이다.

| 파일 | 용도 | 기대 결과 |
|---|---|---|
| `logo/logo_01_fictional_on_white.png` | 흰 배경 로고 | 로고만 남음 |
| `logo/logo_02_fictional_on_white_lowq.jpg` | JPEG 압축 잡음이 있는 로고 | 글자 주변에 잡음이 남지 않음 |
| `logo/logo_03_fictional_on_dark.png` | 어두운 배경, 대비 낮은 글자 | 작은 회색 글자 보존 여부 확인 |
| `logo/logo_04_red_seal_on_white.png` | 빨간 도장, 속이 빈 형태 | 획 사이 배경도 투명 |
| `logo/logo_05_red_seal_over_text_scan.jpg` | 글자와 겹친 도장 스캔 | 오류 없이 완료. 도장만 분리되는지는 품질 관찰용 |
| `png/png_01_logo_rgba_transparent.png` | 이미 투명한 PNG | 투명 영역이 검정·흰색으로 바뀌지 않음 |
| `png/png_02_red_seal_rgba.png` | 반투명 가장자리 | 위와 같음 |
| `png/png_04_palette_trns.png` | 팔레트 PNG + tRNS | 정상 디코딩, 투명도 인식 |
| `format/format_03_lossless_alpha.webp` | 투명 WebP | 정상 디코딩, 투명도 인식 |
| `format/format_11_text_named_as.png` | 이미지가 아닌 텍스트 | `INPUT_UNSUPPORTED` 또는 `INPUT_CORRUPT` |
| `format/format_12_tiny_1x1.png` | 1x1 픽셀 | 크래시 없음 |
| `format/format_13_extreme_aspect_8000x200.png` | 극단적 가로세로 비율 | 크래시 없음, 출력 8000x200 |
| `large/large_90_synthetic_52mp_over_limit.jpg` | 8800x5930 = 52.2MP | `INPUT_TOO_LARGE` |
| `large/large_91_png_bomb_20000x20000.png` | 400MP, 디스크 0.4MB | 픽셀을 풀기 전에 `INPUT_TOO_LARGE`, 메모리 급증 없음 |

### 1.3 사진을 가공한 이미지 (생성 전용)

출처와 라이선스는 원본 사진(1.1절)을 따른다.

| 파일 | 원본 | 기대 결과 |
|---|---|---|
| `exif/exif_01_orient6_portrait.jpg` | portrait_04 | 저장 1600x1067, 보정 후 1067x1600. 얼굴 1 |
| `exif/exif_02_orient8_portrait.jpg` | portrait_09 | 저장 1600x1067, 보정 후 1067x1600. 주 얼굴 1 |
| `exif/exif_03_orient3_group.jpg` | group_03 | 180도 보정. 얼굴 3 |
| `exif/exif_04_orient2_mirror_object.jpg` | object_01 | 좌우 반전 보정. 얼굴 0 |
| `exif/exif_05_orient5_transpose_group.jpg` | group_01 | 저장 1280x1600, 보정 후 1600x1280. 얼굴 7 |
| `exif/exif_06_orient1_with_gps.jpg` | portrait_02 | 얼굴 1. GPS 제거 옵션을 켜면 GPS 없음(좌표는 서울시청으로 넣은 가짜) |
| `exif/exif_07_orient6_gps_group.jpg` | group_10 | 보정 + GPS 제거. 얼굴 2 |
| `png/png_03_photo_feathered_alpha.png` | object_02 | 부드러운 알파가 있는 입력. 얼굴 0 |
| `png/png_05_grayscale_alpha_LA.png` | portrait_05 | 회색조+알파, 왼쪽 1/4 투명. 얼굴 1 |
| `png/png_06_grayscale_16bit.png` | object_01 | 16비트 PNG 정상 디코딩. 얼굴 0 |
| `format/format_01_portrait.bmp` | portrait_05 | BMP. 얼굴 1 |
| `format/format_02_portrait.webp` | portrait_05 | WebP. 얼굴 1 |
| `format/format_04_multipage.tif` | portrait_05, object_02 | 2쪽 중 첫 쪽만 처리. 얼굴 1 |
| `format/format_05_cmyk.jpg` | object_02 | CMYK 색이 반전되지 않음 |
| `format/format_06_progressive.jpg` | object_02 | 정상 디코딩 |
| `format/format_07_grayscale.jpg` | portrait_05 | 정상 디코딩. 얼굴 1 |
| `format/format_08_UPPERCASE_EXT.JPG` | portrait_05 | 대문자 확장자 인식. 얼굴 1 |
| `format/format_09_png_named_as.jpg` | object_02 | 내용(PNG)으로 판별해 처리하거나 명확한 오류 |
| `format/format_10_truncated.jpg` | object_05 | `INPUT_CORRUPT`, 크래시 없음 |
| `portrait/한글 사진 이름 (증명).jpg` | portrait_12 | 한글·공백·괄호 경로 처리. 얼굴 1 |

## 2. PDF (`pdf/`, 커밋 가능)

출처는 모두 `scripts/gen_pdfs.py`이고 본문은 지어낸 문장이다(프로젝트 자체 저작물, CC0 제안). 쪽마다 `FIXTURE:<이름>:P<쪽>/<전체>` 표식이 있어 텍스트를 추출하면 쪽 순서를 검증할 수 있다(스캔형 제외).

"PDFium 실측"은 Linux용 PDFium 159.0.8149.0으로 열고, 첫 쪽을 렌더링하고, 전체 쪽을 새 문서로 가져와 본 결과다. 앱에서 쓰는 PDFium 버전과 다를 수 있다.

| 파일 | 용도 | 쪽 수 | PDFium 실측 | 앱 기대 결과 |
|---|---|---|---|---|
| `text_ko_10p.pdf` | 한글 텍스트 | 10 | 열림 | 정상 |
| `merge_a_3p.pdf` | 합치기 순서(A1~A3) | 3 | 열림 | A+B+C+D = 7쪽, 순서 유지 |
| `merge_b_2p.pdf` | 합치기 순서(B1~B2) | 2 | 열림 | 위와 같음 |
| `merge_c_1p_landscape.pdf` | A4 가로(C1) | 1 | 열림 | 가로 크기 유지 |
| `merge_d_1p_letter.pdf` | Letter(D1) | 1 | 열림 | 612x792pt 유지 |
| `bookmarks_links_6p.pdf` | 책갈피, 내부·외부 링크 | 6 | 열림 | 6쪽. 책갈피 손실은 설계상 알려진 제약 |
| `scan_image_only_4p.pdf` | 스캔형(텍스트 없음, 컬러·회색조) | 4 | 열림 | 정상 |
| `form_acroform_2p.pdf` | 양식 필드 7개 | 2 | 열림 | 2쪽. 필드 보존 여부 관찰(설계상 일부 손실 가능) |
| `mixed_sizes_rotation_12p.pdf` | A4/A3/A5/B5/Letter/영수증/정사각, /Rotate 90·270·180, CropBox | 12 | 열림 | 쪽별 크기, 회전, CropBox 유지 |
| `large_500p.pdf` | 500쪽 | 500 | 열림 | 나누기 30초 이내(BE-13), 순서 1~500. 텍스트 위주라 0.7MB이며 용량 부하 시험용은 아님 |
| `encrypted_open_pw_aes256.pdf` | 열기 암호 `test1234` | 3 | 암호 오류 | `INPUT_ENCRYPTED` |
| `encrypted_open_pw_rc4_128.pdf` | 열기 암호 `test1234`, 옛 방식 | 3 | 암호 오류 | `INPUT_ENCRYPTED` |
| `encrypted_owner_only_aes128.pdf` | 권한 암호만(`owner5678`) | 3 | 열림 | 정상 처리 |
| `with_attachment_3p.pdf` | 첨부 파일 1개 | 3 | 열림 | 3쪽. 첨부 손실은 알려진 제약 |
| `incremental_update_4p.pdf` | 증분 저장(3쪽 + 1쪽) | 4 | 열림 | 4쪽(3쪽이면 실패) |
| `corrupt_bad_startxref.pdf` | xref 위치 오류 | 10 | 복구되어 열림 | 10쪽 정상 처리 |
| `corrupt_stream_garbage.pdf` | 3쪽 내용만 깨짐 | 10 | 열림, 3쪽 텍스트 없음 | 10쪽, 크래시 없음 |
| `corrupt_truncated.pdf` | 60%에서 잘림 | - | 형식 오류 | `INPUT_CORRUPT` |
| `corrupt_header_zeroed.pdf` | 앞 1KB가 0 | - | 형식 오류 | `INPUT_CORRUPT` 또는 `INPUT_DRM`(판별 규칙은 BE-13에서 확정) |
| `empty_0byte.pdf` | 0바이트 | - | 형식 오류 | `INPUT_CORRUPT` |
| `not_pdf_html.pdf` | HTML을 PDF로 저장 | - | 형식 오류 | `INPUT_UNSUPPORTED` 또는 `INPUT_CORRUPT`(BE-13에서 확정) |
| `drm_like_encrypted.pdf` | DRM을 흉내 낸 난수(실제 제품 형식 아님) | - | 형식 오류 | `INPUT_DRM` |
| `한글파일명_시험문서.pdf` | 한글 이름 | 2 | 열림 | 정상 |
| `공백 과 괄호 (최종) [v2] 복사본.pdf` | 공백·괄호 | 3 | 열림 | 정상 |
| `자모분리_NFD_파일명.pdf` | 파일명이 실제로 NFD(macOS 방식) | 2 | 열림 | 정상 |
| `아주긴한글파일명…(10회 반복).pdf` | 긴 이름(84자) | 1 | 열림 | 정상 또는 `OUTPUT_PATH_TOO_LONG` |

- 다시 생성하면 23개는 바이트까지 같고, 암호 PDF 3개는 난수 때문에 해시가 매번 달라진다(쪽 수와 암호는 같음). 해시는 `scripts/pdf_generated.json`에 있다.
- 한글 글꼴은 포함(임베드)하지 않았다. 텍스트 추출은 되지만 CJK 글꼴이 없는 Linux에서 렌더링하면 한글이 비어 보인다. 썸네일 화면 비교에는 글꼴 설치가 필요하다.

## 3. HWP/HWPX (`hwp/`, 커밋 가능)

`scripts/gen_hwpx.py`가 python-hwpx 7.3.2(Apache-2.0, Copyright 2025-2026 airmang)로 만든다. 본문은 지어낸 문장이고, 문서 뼈대는 이 패키지의 기본 템플릿에서 온다.

**한컴오피스 한글에서는 아직 열어 보지 않았다.** 확인한 것은 같은 라이브러리로 다시 읽히는지까지다. 쪽 수는 쪽 나눔으로 의도한 값이다.

| 파일 | 용도 | 기대 결과(한글 설치 PC) |
|---|---|---|
| `hwpx_text_3p.hwpx` | 텍스트, 쪽 나눔 | PDF 3쪽 |
| `hwpx_table_1p.hwpx` | 표 4x3 | PDF 1쪽, 표 유지 |
| `hwpx_picture_1p.hwpx` | 그림(가상 로고) | PDF 1쪽, 그림 유지 |
| `한글 파일명 (시험) 문서.hwpx` | 한글·공백·괄호 경로 | PDF 3쪽 |
| `experimental_text_3p.hwp` | HWP 5.0. 라이브러리의 **실험 기능**으로 생성 | 열리면 PDF 3쪽. 안 열려도 앱 결함으로 보지 않음 |
| `corrupt_truncated.hwpx` | 절반에서 잘림 | `INPUT_CORRUPT` 또는 `DEPENDENCY_FAILED`, 멈춤 없음 |
| `corrupt_plain_zip.hwpx` | HWPX가 아닌 ZIP | 위와 같음 |
| `drm_like_random.hwp` | DRM을 흉내 낸 난수 | `INPUT_DRM` |

한글이 없는 PC에서는 모든 파일이 `DEPENDENCY_MISSING`이어야 한다.

### 사용자 PC 한글에서 직접 만들 파일

지어낸 내용만 쓰고, 업무 문서를 고쳐서 만들지 않는다. 문서 정보(작성자 이름)도 지운다(파일 → 문서 정보). 작성자나 PC 정보가 남을 수 있으므로 확인 전에는 커밋하지 않는다.

| 파일 이름 | 만드는 법 | 확인할 것 |
|---|---|---|
| `real_text_3p.hwp` | 새 문서에 아무 문장, Ctrl+Enter로 3쪽 | PDF 3쪽. HWP 변환의 기준 파일 |
| `real_text_3p.hwpx` | 위 문서를 HWPX로 다른 이름 저장 | 3쪽, HWP와 같은 결과 |
| `real_complex_2p.hwp` | 표(셀 합치기), 그림, 머리말, 쪽 번호, 각주 | 배치 유지 |
| `real_landscape.hwp` | 편집 용지 가로 | 가로 PDF |
| `real_password.hwp` | 문서 암호 `test1234` | `INPUT_ENCRYPTED`, 암호 창에서 멈추지 않음 |
| `real_distribution.hwp` | 배포용 문서로 저장(인쇄 제한) | 명확한 오류, 멈춤 없음 |
| `real_missing_font.hwp` | 다른 PC에 없는 글꼴 사용 | 글꼴 대체 창에서 멈추지 않음 |
| `real_old_97.hwp` | 한글 97 형식(메뉴에 있을 때만) | 변환 또는 명확한 오류 |
